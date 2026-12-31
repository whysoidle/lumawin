//! STA UI Automation providers for the two custom-drawn windows.
#![cfg(windows)]

use std::cell::RefCell;
use std::collections::VecDeque;
use std::ffi::c_void;
use std::ptr::null_mut;
use std::rc::{Rc, Weak};

use windows::Win32::Foundation::{
    E_INVALIDARG, E_OUTOFMEMORY, E_POINTER, HWND, LPARAM, LRESULT, POINT, RECT, S_OK, WPARAM,
};
use windows::Win32::Graphics::Gdi::ClientToScreen;
use windows::Win32::System::Com::SAFEARRAY;
use windows::Win32::System::Ole::{SafeArrayCreateVector, SafeArrayDestroy, SafeArrayPutElement};
use windows::Win32::System::Variant::{VARIANT, VT_I4, VT_UNKNOWN};
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::Input::KeyboardAndMouse::{GetFocus, SetFocus};
use windows::Win32::UI::WindowsAndMessaging::{
    GetWindowRect, ISMEX_REPLIED, ISMEX_SEND, InSendMessageEx, IsIconic, IsWindowVisible,
    PostMessageW, WM_APP,
};
use windows_core::{BOOL, BSTR, Error, HRESULT, IUnknown, Interface, Result, implement, interface};

pub const WM_UIA_CMD: u32 = WM_APP + 21;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UiaRole {
    Button,
    Toggle,
    Slider,
    ListItem,
    Picker,
}

#[derive(Debug, Clone)]
pub struct UiaNode {
    pub display_id: Option<String>,
    pub action_key: u64,
    pub role: UiaRole,
    pub name: String,
    pub help_text: String,
    pub enabled: bool,
    pub checked: bool,
    pub focused: bool,
    pub min_v: f64,
    pub max_v: f64,
    pub cur_v: f64,
    pub small_step: f64,
    pub large_step: f64,
    /// Client-area rectangle in physical pixels.
    pub client_px: RECT,
}

#[derive(Debug, Clone, Copy)]
pub enum UiaCommand {
    Invoke(u64),
    Toggle(u64),
    SetRange(u64, f64),
    Focus(u64),
    SetExpanded(u64, bool),
}

type Tree = Rc<RefCell<UiaTree>>;
type Simple = IRawElementProviderSimple;
type Fragment = IRawElementProviderFragment;

struct Entry {
    id: i32,
    node: UiaNode,
    provider: Simple,
}

pub struct UiaTree {
    hwnd: HWND,
    title: String,
    root: Simple,
    alive: bool,
    next_id: i32,
    revision: u64,
    retired: Vec<Simple>,
    entries: Vec<Entry>,
    queue: VecDeque<(i32, UiaCommand)>,
}

// WM_GETOBJECT can arrive synchronously while the app is borrowed for painting.
// Only the UI thread owns these roots. COM providers hold weak back-references.
thread_local! {
    static ROOTS: RefCell<Vec<(HWND, Simple)>> = const { RefCell::new(Vec::new()) };
}

impl UiaTree {
    pub fn new(hwnd: HWND, title: impl Into<String>) -> Tree {
        let tree = Rc::new_cyclic(|weak| {
            let root = simple(WindowRootProvider(Provider {
                tree: weak.clone(),
                id: None,
            }));
            RefCell::new(Self {
                hwnd,
                title: title.into(),
                alive: true,
                root,
                next_id: 1,
                revision: 0,
                retired: Vec::new(),
                entries: Vec::new(),
                queue: VecDeque::new(),
            })
        });
        ROOTS.with_borrow_mut(|roots| roots.push((hwnd, tree.borrow().root.clone())));
        tree
    }
}

pub fn handle_wm_getobject(hwnd: HWND, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let root = ROOTS.with_borrow(|roots| roots.iter().find(|r| r.0 == hwnd).map(|r| r.1.clone()));
    root.map_or(LRESULT(0), |root| unsafe {
        UiaReturnRawElementProvider(hwnd, wp, lp, &root)
    })
}

pub fn disconnect(tree: &Tree) {
    let (hwnd, root, entries) = {
        let mut t = tree.borrow_mut();
        if !t.alive {
            return;
        }
        t.alive = false;
        t.queue.clear();
        let mut retired = std::mem::take(&mut t.retired);
        retired.extend(t.entries.drain(..).map(|e| e.provider));
        (t.hwnd, t.root.clone(), retired)
    };
    ROOTS.with_borrow_mut(|roots| roots.retain(|r| r.0 != hwnd));
    for provider in entries {
        unsafe {
            let _ = UiaDisconnectProvider(&provider);
        }
    }
    unsafe {
        let _ = UiaDisconnectProvider(&root);
    }
}

pub fn destroyed(hwnd: HWND) {
    unsafe {
        UiaReturnRawElementProvider(hwnd, WPARAM(0), LPARAM(0), None);
    }
}

fn uia_error(code: u32) -> Error {
    Error::from_hresult(HRESULT(code as i32))
}

fn unavailable() -> Error {
    uia_error(UIA_E_ELEMENTNOTAVAILABLE)
}

fn make_runtime_id(id: i32) -> Result<*mut SAFEARRAY> {
    unsafe {
        let sa = SafeArrayCreateVector(VT_I4, 0, 2);
        if sa.is_null() {
            return Err(Error::from_hresult(E_OUTOFMEMORY));
        }
        for (index, value) in [(0, UiaAppendRuntimeId as i32), (1, id)] {
            if let Err(err) = SafeArrayPutElement(sa, &index, std::ptr::from_ref(&value).cast()) {
                let _ = SafeArrayDestroy(sa);
                return Err(err);
            }
        }
        Ok(sa)
    }
}

// windows 0.61 generates non-null Result<I> for these nullable UIA methods.
// Err(Error::empty()) returns S_OK without writing the caller's uninitialized
// pointer. Keep the SDK vtable order and explicitly write every output instead.
#[interface("d6dd68d1-86fd-4332-8666-9abedea2d24c")]
unsafe trait AbiSimple: windows_core::IUnknown {
    fn options(&self, out: *mut ProviderOptions) -> HRESULT;
    fn pattern(&self, id: UIA_PATTERN_ID, out: *mut *mut c_void) -> HRESULT;
    fn property(&self, id: UIA_PROPERTY_ID, out: *mut VARIANT) -> HRESULT;
    fn host(&self, out: *mut *mut c_void) -> HRESULT;
}
#[interface("f7063da8-8359-439c-9297-bbc5299a7d87")]
unsafe trait AbiFragment: windows_core::IUnknown {
    fn navigate(&self, direction: NavigateDirection, out: *mut *mut c_void) -> HRESULT;
    fn runtime_id(&self, out: *mut *mut SAFEARRAY) -> HRESULT;
    fn bounds(&self, out: *mut UiaRect) -> HRESULT;
    fn embedded(&self, out: *mut *mut SAFEARRAY) -> HRESULT;
    fn focus(&self) -> HRESULT;
    fn root(&self, out: *mut *mut c_void) -> HRESULT;
}
#[interface("620ce2a5-ab8f-40a9-86cb-de3c75599b58")]
unsafe trait AbiRoot: windows_core::IUnknown {
    fn at_point(&self, x: f64, y: f64, out: *mut *mut c_void) -> HRESULT;
    fn focused(&self, out: *mut *mut c_void) -> HRESULT;
}

fn simple(provider: impl Into<AbiSimple>) -> Simple {
    // Same IID and ABI, transferring the owned COM reference exactly once.
    unsafe { Simple::from_raw(provider.into().into_raw()) }
}

unsafe fn output<T: Default>(out: *mut T, f: impl FnOnce() -> Result<T>) -> HRESULT {
    if out.is_null() {
        return E_POINTER;
    }
    match f() {
        Ok(value) => {
            unsafe { out.write(value) };
            S_OK
        }
        Err(err) => {
            unsafe { out.write(T::default()) };
            err.into()
        }
    }
}

struct Provider {
    tree: Weak<RefCell<UiaTree>>,
    id: Option<i32>,
}

// The default #[implement] advertises IAgileObject and a free-threaded
// marshaler, neither of which is safe with Rc or HWND thread affinity.
#[implement(AbiSimple, AbiFragment, AbiRoot, ISelectionProvider, Agile = false)]
struct WindowRootProvider(Provider);
#[implement(
    AbiSimple,
    AbiFragment,
    IInvokeProvider,
    IToggleProvider,
    IRangeValueProvider,
    ISelectionItemProvider,
    IExpandCollapseProvider,
    Agile = false
)]
struct ControlProvider(Provider);

trait HasProvider {
    fn provider(&self) -> &Provider;
}
impl HasProvider for WindowRootProvider_Impl {
    fn provider(&self) -> &Provider {
        &self.0
    }
}
impl HasProvider for ControlProvider_Impl {
    fn provider(&self) -> &Provider {
        &self.0
    }
}

impl Provider {
    // No outgoing Win32/UIA calls inside read closures. Copy the necessary
    // state, release the RefCell guard, then allow synchronous callbacks.
    fn read<T>(&self, f: impl FnOnce(&UiaTree, Option<usize>) -> T) -> Result<T> {
        let tree = self.tree.upgrade().ok_or_else(unavailable)?;
        let t = tree.try_borrow().map_err(|_| unavailable())?;
        if !t.alive {
            return Err(unavailable());
        }
        let index = self
            .id
            .map(|id| {
                t.entries
                    .iter()
                    .position(|e| e.id == id)
                    .ok_or_else(unavailable)
            })
            .transpose()?;
        Ok(f(&t, index))
    }

    fn hwnd(&self) -> Result<HWND> {
        self.read(|t, _| t.hwnd)
    }

    fn node(&self) -> Result<UiaNode> {
        self.read(|t, i| i.map(|i| t.entries[i].node.clone()))?
            .ok_or_else(unavailable)
    }

    fn role(&self, role: UiaRole) -> Result<UiaNode> {
        let n = self.node()?;
        if n.role != role {
            return Err(uia_error(UIA_E_NOTSUPPORTED));
        }
        Ok(n)
    }

    fn send(&self, cmd: UiaCommand) -> Result<()> {
        let tree = self.tree.upgrade().ok_or_else(unavailable)?;
        let id = self.id.ok_or_else(unavailable)?;
        let hwnd = self.hwnd()?;
        if !unsafe { IsWindowVisible(hwnd) }.as_bool() {
            return Err(unavailable());
        }
        if !self.node()?.enabled {
            return Err(uia_error(UIA_E_ELEMENTNOTENABLED));
        }
        // PostMessageW is asynchronous. Do not retain a command on post failure.
        unsafe {
            PostMessageW(Some(hwnd), WM_UIA_CMD, WPARAM(0), LPARAM(0))?;
        }
        tree.try_borrow_mut()
            .map_err(|_| unavailable())?
            .queue
            .push_back((id, cmd));
        Ok(())
    }
}

pub fn pop_command(tree: &Tree) -> Option<(UiaCommand, Option<String>)> {
    let mut t = tree.borrow_mut();
    while let Some((id, cmd)) = t.queue.pop_front() {
        if let Some(e) = t.entries.iter().find(|e| e.id == id && e.node.enabled) {
            return Some((cmd, e.node.display_id.clone()));
        }
    }
    None
}

impl UiaNode {
    fn clipped(&self) -> bool {
        let r = self.client_px;
        r.right <= r.left || r.bottom <= r.top
    }

    fn supports(&self, id: UIA_PATTERN_ID) -> bool {
        match self.role {
            UiaRole::Button => id == UIA_InvokePatternId,
            UiaRole::Toggle => id == UIA_TogglePatternId,
            UiaRole::Slider => id == UIA_RangeValuePatternId,
            UiaRole::ListItem => id == UIA_SelectionItemPatternId || id == UIA_InvokePatternId,
            UiaRole::Picker => id == UIA_ExpandCollapsePatternId,
        }
    }

    fn property(&self, id: UIA_PROPERTY_ID, hwnd: HWND) -> VARIANT {
        if id == UIA_ControlTypePropertyId {
            let ct = match self.role {
                UiaRole::Button | UiaRole::Picker => UIA_ButtonControlTypeId,
                UiaRole::Toggle => UIA_CheckBoxControlTypeId,
                UiaRole::Slider => UIA_SliderControlTypeId,
                UiaRole::ListItem => UIA_ListItemControlTypeId,
            };
            return ct.0.into();
        }
        if id == UIA_NamePropertyId {
            return BSTR::from(self.name.as_str()).into();
        }
        if id == UIA_HelpTextPropertyId && !self.help_text.is_empty() {
            return BSTR::from(self.help_text.as_str()).into();
        }
        if id == UIA_AutomationIdPropertyId {
            return BSTR::from(format!("ctrl_{:x}", self.action_key)).into();
        }
        if id == UIA_IsEnabledPropertyId || id == UIA_IsKeyboardFocusablePropertyId {
            return self.enabled.into();
        }
        if id == UIA_IsOffscreenPropertyId {
            return (self.clipped()
                || unsafe { IsIconic(hwnd).as_bool() || !IsWindowVisible(hwnd).as_bool() })
            .into();
        }
        if id == UIA_HasKeyboardFocusPropertyId {
            return (self.focused && unsafe { GetFocus() } == hwnd).into();
        }
        VARIANT::default()
    }
}

impl<T: HasProvider> AbiSimple_Impl for T {
    unsafe fn options(&self, out: *mut ProviderOptions) -> HRESULT {
        unsafe {
            output(out, || {
                Ok(ProviderOptions_ServerSideProvider | ProviderOptions_UseComThreading)
            })
        }
    }

    unsafe fn pattern(&self, id: UIA_PATTERN_ID, out: *mut *mut c_void) -> HRESULT {
        unsafe {
            output(out, || {
                let target = self.provider().read(|t, i| match i {
                    Some(i) => t.entries[i]
                        .node
                        .supports(id)
                        .then(|| t.entries[i].provider.clone()),
                    None => (id == UIA_SelectionPatternId
                        && t.entries.iter().any(|e| e.node.role == UiaRole::ListItem))
                    .then(|| t.root.clone()),
                })?;
                match target {
                    Some(provider) => Ok(provider.cast::<IUnknown>()?.into_raw()),
                    None => Ok(null_mut()),
                }
            })
        }
    }

    unsafe fn property(&self, id: UIA_PROPERTY_ID, out: *mut VARIANT) -> HRESULT {
        unsafe {
            output(out, || {
                let p = self.provider();
                let hwnd = p.hwnd()?;
                if id == UIA_IsControlElementPropertyId || id == UIA_IsContentElementPropertyId {
                    return Ok(true.into());
                }
                if p.id.is_some() {
                    return Ok(p.node()?.property(id, hwnd));
                }
                if id == UIA_ControlTypePropertyId {
                    return Ok(UIA_WindowControlTypeId.0.into());
                }
                if id == UIA_NamePropertyId {
                    return Ok(BSTR::from(p.read(|t, _| t.title.clone())?).into());
                }
                Ok(VARIANT::default())
            })
        }
    }

    unsafe fn host(&self, out: *mut *mut c_void) -> HRESULT {
        unsafe {
            output(out, || {
                let p = self.provider();
                let hwnd = p.hwnd()?;
                if p.id.is_none() {
                    Ok(UiaHostProviderFromHwnd(hwnd)?.into_raw())
                } else {
                    Ok(null_mut())
                }
            })
        }
    }
}

fn fragment(provider: Option<Simple>) -> Result<*mut c_void> {
    match provider {
        Some(s) => Ok(s.cast::<Fragment>()?.into_raw()),
        None => Ok(null_mut()),
    }
}

fn client_origin(hwnd: HWND) -> Result<POINT> {
    let mut origin = POINT::default();
    if !unsafe { ClientToScreen(hwnd, &mut origin) }.as_bool() {
        return Err(unavailable());
    }
    Ok(origin)
}

impl<T: HasProvider> AbiFragment_Impl for T {
    unsafe fn navigate(&self, direction: NavigateDirection, out: *mut *mut c_void) -> HRESULT {
        unsafe {
            output(out, || {
                fragment(self.provider().read(|t, index| {
                    let entry = match index {
                        None if direction == NavigateDirection_FirstChild => t.entries.first(),
                        None if direction == NavigateDirection_LastChild => t.entries.last(),
                        Some(_) if direction == NavigateDirection_Parent => {
                            return Some(t.root.clone());
                        }
                        Some(i) if direction == NavigateDirection_NextSibling => {
                            t.entries.get(i + 1)
                        }
                        Some(i) if direction == NavigateDirection_PreviousSibling => {
                            t.entries.get(i.checked_sub(1)?)
                        }
                        _ => None,
                    };
                    entry.map(|e| e.provider.clone())
                })?)
            })
        }
    }

    unsafe fn runtime_id(&self, out: *mut *mut SAFEARRAY) -> HRESULT {
        unsafe {
            output(out, || {
                // The HWND host supplies the root ID. Child IDs stay available
                // during UiaDisconnectProvider, even after removal from the tree.
                self.provider().id.map_or(Ok(null_mut()), make_runtime_id)
            })
        }
    }

    unsafe fn bounds(&self, out: *mut UiaRect) -> HRESULT {
        unsafe {
            output(out, || {
                let p = self.provider();
                let hwnd = p.hwnd()?;
                let (rc, origin) = if p.id.is_some() {
                    let n = p.node()?;
                    if n.clipped() {
                        return Ok(UiaRect::default());
                    }
                    (n.client_px, client_origin(hwnd)?)
                } else {
                    let mut rc = RECT::default();
                    GetWindowRect(hwnd, &mut rc).map_err(|_| unavailable())?;
                    (rc, POINT::default())
                };
                Ok(UiaRect {
                    left: f64::from(rc.left) + f64::from(origin.x),
                    top: f64::from(rc.top) + f64::from(origin.y),
                    width: f64::from(rc.right.saturating_sub(rc.left).max(0)),
                    height: f64::from(rc.bottom.saturating_sub(rc.top).max(0)),
                })
            })
        }
    }

    unsafe fn embedded(&self, out: *mut *mut SAFEARRAY) -> HRESULT {
        unsafe { output(out, || self.provider().read(|_, _| null_mut())) }
    }

    unsafe fn focus(&self) -> HRESULT {
        let p = self.provider();
        let result = if p.id.is_some() {
            p.node()
                .and_then(|n| p.send(UiaCommand::Focus(n.action_key)))
        } else {
            p.hwnd().and_then(|hwnd| unsafe {
                let _ = SetFocus(Some(hwnd));
                if GetFocus() == hwnd {
                    Ok(())
                } else {
                    Err(unavailable())
                }
            })
        };
        result.into()
    }

    unsafe fn root(&self, out: *mut *mut c_void) -> HRESULT {
        unsafe {
            output(out, || {
                Ok(self
                    .provider()
                    .read(|t, _| t.root.clone())?
                    .cast::<IRawElementProviderFragmentRoot>()?
                    .into_raw())
            })
        }
    }
}

impl AbiRoot_Impl for WindowRootProvider_Impl {
    unsafe fn at_point(&self, x: f64, y: f64, out: *mut *mut c_void) -> HRESULT {
        unsafe {
            output(out, || {
                let origin = client_origin(self.0.hwnd()?)?;
                let (x, y) = (x - f64::from(origin.x), y - f64::from(origin.y));
                fragment(self.0.read(|t, _| {
                    t.entries
                        .iter()
                        .rev()
                        .find(|e| {
                            let r = e.node.client_px;
                            x >= f64::from(r.left)
                                && x < f64::from(r.right)
                                && y >= f64::from(r.top)
                                && y < f64::from(r.bottom)
                        })
                        .map(|e| e.provider.clone())
                })?)
            })
        }
    }

    unsafe fn focused(&self, out: *mut *mut c_void) -> HRESULT {
        unsafe {
            output(out, || {
                if GetFocus() != self.0.hwnd()? {
                    return Ok(null_mut());
                }
                fragment(self.0.read(|t, _| {
                    t.entries
                        .iter()
                        .find(|e| e.node.focused)
                        .map(|e| e.provider.clone())
                })?)
            })
        }
    }
}
impl IInvokeProvider_Impl for ControlProvider_Impl {
    fn Invoke(&self) -> Result<()> {
        let n = self.0.node()?;
        if !n.supports(UIA_InvokePatternId) {
            return Err(uia_error(UIA_E_NOTSUPPORTED));
        }
        self.0.send(UiaCommand::Invoke(n.action_key))
    }
}

fn toggle(checked: bool) -> ToggleState {
    if checked {
        ToggleState_On
    } else {
        ToggleState_Off
    }
}

impl IToggleProvider_Impl for ControlProvider_Impl {
    fn Toggle(&self) -> Result<()> {
        self.0
            .send(UiaCommand::Toggle(self.0.role(UiaRole::Toggle)?.action_key))
    }
    fn ToggleState(&self) -> Result<ToggleState> {
        Ok(toggle(self.0.role(UiaRole::Toggle)?.checked))
    }
}

impl IRangeValueProvider_Impl for ControlProvider_Impl {
    fn SetValue(&self, val: f64) -> Result<()> {
        let n = self.0.role(UiaRole::Slider)?;
        if !val.is_finite() || !(n.min_v..=n.max_v).contains(&val) {
            return Err(Error::from_hresult(E_INVALIDARG));
        }
        self.0.send(UiaCommand::SetRange(n.action_key, val))
    }
    fn Value(&self) -> Result<f64> {
        Ok(self.0.role(UiaRole::Slider)?.cur_v)
    }
    fn IsReadOnly(&self) -> Result<BOOL> {
        Ok((!self.0.role(UiaRole::Slider)?.enabled).into())
    }
    fn Maximum(&self) -> Result<f64> {
        Ok(self.0.role(UiaRole::Slider)?.max_v)
    }
    fn Minimum(&self) -> Result<f64> {
        Ok(self.0.role(UiaRole::Slider)?.min_v)
    }
    fn LargeChange(&self) -> Result<f64> {
        Ok(self.0.role(UiaRole::Slider)?.large_step)
    }
    fn SmallChange(&self) -> Result<f64> {
        Ok(self.0.role(UiaRole::Slider)?.small_step)
    }
}

fn expansion(open: bool) -> ExpandCollapseState {
    if open {
        ExpandCollapseState_Expanded
    } else {
        ExpandCollapseState_Collapsed
    }
}

impl IExpandCollapseProvider_Impl for ControlProvider_Impl {
    fn Expand(&self) -> Result<()> {
        self.0.send(UiaCommand::SetExpanded(
            self.0.role(UiaRole::Picker)?.action_key,
            true,
        ))
    }
    fn Collapse(&self) -> Result<()> {
        self.0.send(UiaCommand::SetExpanded(
            self.0.role(UiaRole::Picker)?.action_key,
            false,
        ))
    }
    fn ExpandCollapseState(&self) -> Result<ExpandCollapseState> {
        Ok(expansion(self.0.role(UiaRole::Picker)?.checked))
    }
}

impl ISelectionItemProvider_Impl for ControlProvider_Impl {
    fn Select(&self) -> Result<()> {
        self.0.send(UiaCommand::Invoke(
            self.0.role(UiaRole::ListItem)?.action_key,
        ))
    }
    fn AddToSelection(&self) -> Result<()> {
        if self.IsSelected()?.as_bool() {
            Ok(())
        } else {
            Err(uia_error(UIA_E_INVALIDOPERATION))
        }
    }
    fn RemoveFromSelection(&self) -> Result<()> {
        if self.IsSelected()?.as_bool() {
            Err(uia_error(UIA_E_INVALIDOPERATION))
        } else {
            Ok(())
        }
    }
    fn IsSelected(&self) -> Result<BOOL> {
        Ok(self.0.role(UiaRole::ListItem)?.checked.into())
    }
    fn SelectionContainer(&self) -> Result<Simple> {
        self.0.role(UiaRole::ListItem)?;
        self.0.read(|t, _| t.root.clone())
    }
}

impl ISelectionProvider_Impl for WindowRootProvider_Impl {
    fn GetSelection(&self) -> Result<*mut SAFEARRAY> {
        let selected = self.0.read(|t, _| {
            t.entries
                .iter()
                .find(|e| e.node.role == UiaRole::ListItem && e.node.checked)
                .map(|e| e.provider.clone())
        })?;
        unsafe {
            let sa = SafeArrayCreateVector(VT_UNKNOWN, 0, u32::from(selected.is_some()));
            if sa.is_null() {
                return Err(Error::from_hresult(E_OUTOFMEMORY));
            }
            // VT_UNKNOWN takes the interface pointer directly and AddRefs it.
            if let Some(selected) = selected
                && let Err(err) = SafeArrayPutElement(sa, &0, selected.as_raw())
            {
                let _ = SafeArrayDestroy(sa);
                return Err(err);
            }
            Ok(sa)
        }
    }
    fn CanSelectMultiple(&self) -> Result<BOOL> {
        self.0.read(|_, _| false.into())
    }
    fn IsSelectionRequired(&self) -> Result<BOOL> {
        self.0.read(|_, _| true.into())
    }
}

enum Change {
    Structure,
    Event(UIA_EVENT_ID),
    Property(UIA_PROPERTY_ID, VARIANT, VARIANT),
}

impl Change {
    fn raise(self, provider: &Simple) {
        unsafe {
            let _ = match self {
                Self::Structure => UiaRaiseStructureChangedEvent(
                    provider,
                    StructureChangeType_ChildrenInvalidated,
                    null_mut(),
                    0,
                ),
                Self::Event(id) => UiaRaiseAutomationEvent(provider, id),
                Self::Property(id, old, new) => {
                    UiaRaiseAutomationPropertyChangedEvent(provider, id, &old, &new)
                }
            };
        }
    }
}

fn collect_changes(old: &UiaNode, new: &UiaNode, mut emit: impl FnMut(Change)) {
    if old.clipped() != new.clipped() {
        emit(Change::Property(
            UIA_IsOffscreenPropertyId,
            old.clipped().into(),
            new.clipped().into(),
        ));
    }
    if old.enabled != new.enabled {
        emit(Change::Property(
            UIA_IsEnabledPropertyId,
            old.enabled.into(),
            new.enabled.into(),
        ));
    }
    if new.role == UiaRole::Slider && old.cur_v != new.cur_v {
        emit(Change::Property(
            UIA_RangeValueValuePropertyId,
            old.cur_v.into(),
            new.cur_v.into(),
        ));
    }
    if old.checked == new.checked {
        return;
    }
    match new.role {
        UiaRole::Toggle => emit(Change::Property(
            UIA_ToggleToggleStatePropertyId,
            toggle(old.checked).0.into(),
            toggle(new.checked).0.into(),
        )),
        UiaRole::Picker => emit(Change::Property(
            UIA_ExpandCollapseExpandCollapseStatePropertyId,
            expansion(old.checked).0.into(),
            expansion(new.checked).0.into(),
        )),
        UiaRole::ListItem => {
            emit(Change::Property(
                UIA_SelectionItemIsSelectedPropertyId,
                old.checked.into(),
                new.checked.into(),
            ));
            if new.checked {
                emit(Change::Event(UIA_SelectionItem_ElementSelectedEventId));
            }
        }
        _ => {}
    }
}

impl UiaTree {
    fn update(
        &mut self,
        weak: Weak<RefCell<UiaTree>>,
        nodes: Vec<UiaNode>,
        listening: bool,
    ) -> Vec<(Simple, Change)> {
        self.revision = self.revision.wrapping_add(1);
        let mut changes = Vec::new();
        let mut old = std::mem::take(&mut self.entries);
        // The common case is a repaint with identical hit order. Consume
        // from the end so each removal in that case is constant time.
        old.reverse();
        let mut structure = old.len() != nodes.len();
        self.entries.reserve(nodes.len());
        for node in nodes {
            let pos = old.iter().rposition(|e| {
                e.node.action_key == node.action_key
                    && e.node.role == node.role
                    && e.node.display_id == node.display_id
            });
            structure |= pos.is_none_or(|pos| pos + 1 != old.len());
            let mut gained_focus = node.focused;
            let (id, provider) = if let Some(pos) = pos {
                let e = old.remove(pos);
                if listening {
                    gained_focus &= !e.node.focused;
                    collect_changes(&e.node, &node, |change| {
                        changes.push((e.provider.clone(), change))
                    });
                }
                (e.id, e.provider)
            } else {
                let id = self.next_id;
                self.next_id = id.wrapping_add(1);
                (
                    id,
                    simple(ControlProvider(Provider {
                        tree: weak.clone(),
                        id: Some(id),
                    })),
                )
            };
            if listening && gained_focus {
                changes.push((
                    provider.clone(),
                    Change::Event(UIA_AutomationFocusChangedEventId),
                ));
            }
            self.entries.push(Entry { id, node, provider });
        }
        if listening && structure {
            changes.insert(0, (self.root.clone(), Change::Structure));
        }
        self.retired.extend(old.into_iter().map(|e| e.provider));
        if self.entries.is_empty() {
            self.queue.clear();
        }
        changes
    }
}

/// Called after releasing the app borrow. UIA can synchronously ask for the
/// updated values, repaint, or even close the window while handling an event.
pub fn publish(tree: &Tree, mut nodes: Vec<UiaNode>) {
    let hwnd = tree.borrow().hwnd;
    if unsafe { GetFocus() } != hwnd {
        for node in &mut nodes {
            node.focused = false;
        }
    }
    // A cross-thread SendMessage cannot issue outbound COM calls. Retire
    // removed children now and disconnect them on the next paint or shutdown.
    let can_call = unsafe { InSendMessageEx(None) } & (ISMEX_SEND | ISMEX_REPLIED) != ISMEX_SEND;
    let listening = can_call && unsafe { UiaClientsAreListening() }.as_bool();
    let (revision, changes, retired) = {
        let mut t = tree.borrow_mut();
        if !t.alive {
            return;
        }
        let changes = t.update(Rc::downgrade(tree), nodes, listening);
        let retired = if can_call {
            std::mem::take(&mut t.retired)
        } else {
            Vec::new()
        };
        (t.revision, changes, retired)
    };
    for provider in retired {
        unsafe {
            let _ = UiaDisconnectProvider(&provider);
        }
    }
    for (provider, change) in changes {
        let current = {
            let t = tree.borrow();
            t.alive && t.revision == revision
        };
        if !current {
            break;
        }
        change.raise(&provider);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::System::Com::IAgileObject;
    use windows::Win32::System::Ole::{SafeArrayGetElement, SafeArrayGetUBound};

    fn node(key: u64, display: &str, role: UiaRole) -> UiaNode {
        UiaNode {
            display_id: Some(display.to_owned()),
            action_key: key,
            role,
            name: "test".into(),
            help_text: String::new(),
            enabled: true,
            checked: false,
            focused: false,
            min_v: 0.0,
            max_v: 100.0,
            cur_v: 50.0,
            small_step: 1.0,
            large_step: 10.0,
            client_px: RECT::default(),
        }
    }

    fn update(tree: &Tree, nodes: Vec<UiaNode>) -> Vec<(Simple, Change)> {
        tree.borrow_mut().update(Rc::downgrade(tree), nodes, true)
    }

    #[test]
    fn sdk_vtables_write_null_even_with_nonzero_output_storage() -> Result<()> {
        assert_eq!(AbiSimple::IID, Simple::IID);
        assert_eq!(AbiFragment::IID, Fragment::IID);
        assert_eq!(AbiRoot::IID, IRawElementProviderFragmentRoot::IID);
        let tree = UiaTree::new(HWND::default(), "test");
        let s = tree.borrow().root.clone();
        let f = s.cast::<Fragment>()?;
        let root = s.cast::<IRawElementProviderFragmentRoot>()?;
        assert!(s.cast::<IAgileObject>().is_err());
        unsafe {
            let mut out = s.as_raw();
            assert_eq!(
                (s.vtable().GetPatternProvider)(s.as_raw(), UIA_InvokePatternId, &mut out),
                S_OK
            );
            assert!(out.is_null());
            out = s.as_raw();
            assert_eq!(
                (f.vtable().Navigate)(f.as_raw(), NavigateDirection_FirstChild, &mut out),
                S_OK
            );
            assert!(out.is_null());
            out = s.as_raw();
            assert_eq!((root.vtable().GetFocus)(root.as_raw(), &mut out), S_OK);
            assert!(out.is_null());
            assert_eq!(
                (root.vtable().GetFocus)(root.as_raw(), null_mut()),
                E_POINTER
            );
            assert!(f.GetRuntimeId()?.is_null());

            update(&tree, vec![node(1, "a", UiaRole::Button)]);
            let child = f.Navigate(NavigateDirection_FirstChild)?.cast::<Simple>()?;
            assert!(child.cast::<IAgileObject>().is_err());
            out = s.as_raw();
            assert_eq!(
                (child.vtable().HostRawElementProvider)(child.as_raw(), &mut out),
                S_OK
            );
            assert!(out.is_null());
            let _guard = tree.borrow_mut();
            out = s.as_raw();
            assert_eq!(
                (child.vtable().GetPatternProvider)(child.as_raw(), UIA_InvokePatternId, &mut out),
                unavailable().code()
            );
            assert!(out.is_null());
        }
        Ok(())
    }

    #[test]
    fn child_identity_survives_reordering_but_never_retargets_a_new_display() -> Result<()> {
        let tree = UiaTree::new(HWND::default(), "test");
        let slider = node(1, "a", UiaRole::Slider);
        update(&tree, vec![slider.clone()]);
        let child = tree.borrow().entries[0].provider.clone();
        let id = tree.borrow().entries[0].id;
        let range = unsafe { child.GetPatternProvider(UIA_RangeValuePatternId)? }
            .cast::<IRangeValueProvider>()?;
        unsafe {
            assert_eq!(range.SetValue(f64::NAN).unwrap_err().code(), E_INVALIDARG);
            let sa = child.cast::<Fragment>()?.GetRuntimeId()?;
            assert_eq!(SafeArrayGetUBound(sa, 1)?, 1);
            for (index, expected) in [(0, UiaAppendRuntimeId as i32), (1, id)] {
                let mut value = 0i32;
                SafeArrayGetElement(sa, &index, std::ptr::from_mut(&mut value).cast())?;
                assert_eq!(value, expected);
            }
            SafeArrayDestroy(sa)?;
        }
        update(&tree, vec![node(2, "a", UiaRole::Button), slider.clone()]);
        assert_eq!(child.as_raw(), tree.borrow().entries[1].provider.as_raw());
        tree.borrow_mut()
            .queue
            .push_back((id, UiaCommand::SetRange(1, 25.0)));
        update(&tree, vec![node(1, "b", UiaRole::Slider)]);
        assert!(pop_command(&tree).is_none());
        update(&tree, vec![slider]);
        assert_ne!(id, tree.borrow().entries[0].id);
        assert_eq!(
            unsafe { range.Value() }.unwrap_err().code(),
            unavailable().code()
        );
        Ok(())
    }

    #[test]
    fn selection_array_and_picker_patterns_match_the_published_controls() -> Result<()> {
        let tree = UiaTree::new(HWND::default(), "test");
        let mut item = node(1, "a", UiaRole::ListItem);
        item.checked = true;
        update(&tree, vec![item, node(2, "a", UiaRole::Picker)]);
        let root = tree.borrow().root.clone();
        let picker = tree.borrow().entries[1].provider.clone();
        unsafe {
            let selection = root
                .GetPatternProvider(UIA_SelectionPatternId)?
                .cast::<ISelectionProvider>()?;
            let sa = selection.GetSelection()?;
            assert_eq!(SafeArrayGetUBound(sa, 1)?, 0);
            let mut selected: *mut c_void = null_mut();
            SafeArrayGetElement(sa, &0, std::ptr::from_mut(&mut selected).cast())?;
            SafeArrayDestroy(sa)?;
            assert!(!selected.is_null());
            let item = IUnknown::from_raw(selected).cast::<ISelectionItemProvider>()?;
            assert!(item.IsSelected()?.as_bool());
            assert_eq!(item.SelectionContainer()?.as_raw(), root.as_raw());
            let expand = picker
                .GetPatternProvider(UIA_ExpandCollapsePatternId)?
                .cast::<IExpandCollapseProvider>()?;
            assert_eq!(expand.ExpandCollapseState()?, ExpandCollapseState_Collapsed);
        }
        Ok(())
    }

    #[test]
    fn publish_changes_only_once_for_value_focus_and_toggle() {
        let tree = UiaTree::new(HWND::default(), "test");
        let mut nodes = vec![node(1, "a", UiaRole::Slider), node(2, "a", UiaRole::Toggle)];
        update(&tree, nodes.clone());
        nodes[0].cur_v = 25.0;
        nodes[0].focused = true;
        nodes[1].checked = true;
        let changes = update(&tree, nodes.clone());
        assert_eq!(changes.len(), 3);
        assert!(
            matches!(changes[0].1, Change::Property(id, ..) if id == UIA_RangeValueValuePropertyId)
        );
        assert!(
            matches!(changes[1].1, Change::Event(id) if id == UIA_AutomationFocusChangedEventId)
        );
        assert!(
            matches!(changes[2].1, Change::Property(id, ..) if id == UIA_ToggleToggleStatePropertyId)
        );
        assert!(update(&tree, nodes).is_empty());
    }
}
