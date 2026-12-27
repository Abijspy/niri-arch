//! Checks the password of the person who is logged in, with PAM. The only unsafe code of the lock screen.
use libc::{c_char, c_int, c_void};
use std::ffi::{CStr, CString};
use std::path::Path;
use std::ptr;

const SUCCESS: c_int = 0;
const BUF_ERR: c_int = 5;
const AUTH_ERR: c_int = 7;
const CONV_ERR: c_int = 19;
const PROMPT_HIDDEN: c_int = 1;
const PROMPT_SHOWN: c_int = 2;
const REFRESH_CRED: c_int = 0x10;
/// Tells PAM modules that this was only a check, not the end of a session
const SILENT: c_int = 0x8000;

#[repr(C)]
struct Message {
    style: c_int,
    text: *const c_char,
}
#[repr(C)]
struct Response {
    text: *mut c_char,
    code: c_int,
}
#[repr(C)]
struct Conversation {
    ask: extern "C" fn(c_int, *mut *const Message, *mut *mut Response, *mut c_void) -> c_int,
    data: *mut c_void,
}
#[link(name = "pam")]
extern "C" {
    fn pam_start(service: *const c_char, user: *const c_char, talk: *const Conversation, handle: *mut *mut c_void) -> c_int;
    fn pam_authenticate(handle: *mut c_void, flags: c_int) -> c_int;
    fn pam_setcred(handle: *mut c_void, flags: c_int) -> c_int;
    fn pam_end(handle: *mut c_void, status: c_int) -> c_int;
    fn pam_strerror(handle: *mut c_void, code: c_int) -> *const c_char;
}

struct Talk {
    user: CString,
    password: CString,
    said: Vec<String>,
}

/// PAM's questions. The answers must come from malloc, because PAM frees them.
extern "C" fn answer(count: c_int, messages: *mut *const Message, out: *mut *mut Response, data: *mut c_void) -> c_int {
    if !(1..=32).contains(&count) || messages.is_null() || out.is_null() || data.is_null() {
        return CONV_ERR;
    }
    let count = count as usize;
    // SAFETY: `data` is the Talk that check() keeps alive during the whole conversation, PAM passes
    // `count` valid messages, and `replies` has room for as many answers.
    unsafe {
        let talk = &mut *data.cast::<Talk>();
        let replies = libc::calloc(count, size_of::<Response>()).cast::<Response>();
        if replies.is_null() {
            return BUF_ERR;
        }
        for i in 0..count {
            let message = &**messages.add(i);
            match message.style {
                PROMPT_HIDDEN => (*replies.add(i)).text = libc::strdup(talk.password.as_ptr()),
                PROMPT_SHOWN => (*replies.add(i)).text = libc::strdup(talk.user.as_ptr()),
                _ if !message.text.is_null() => talk.said.push(CStr::from_ptr(message.text).to_string_lossy().trim().to_owned()),
                _ => {}
            }
        }
        *out = replies;
    }
    SUCCESS
}

/// Without a file of its own PAM refuses everybody, so take one that is there.
fn service() -> &'static str {
    ["desktop-lock", "swaylock", "login"].into_iter().find(|name| ["/etc/pam.d", "/usr/lib/pam.d"].iter().any(|d| Path::new(d).join(name).is_file())).unwrap_or("login")
}

/// Is this the user's password? If not: what to tell them.
pub fn check(user: &str, password: String) -> Result<(), String> {
    let wrong = || "That password didn't work. Try again.".to_owned();
    let (Ok(service), Ok(user), Ok(password)) = (CString::new(service()), CString::new(user), CString::new(password)) else { return Err(wrong()) };
    let mut talk = Box::new(Talk { user, password, said: vec![] });
    let data: *mut Talk = &mut *talk;
    let conversation = Conversation { ask: answer, data: data.cast() };
    let mut handle = ptr::null_mut();
    // SAFETY: all pointers stay valid until pam_end, and the handle is only used after a successful start.
    let (code, reason) = unsafe {
        let code = pam_start(service.as_ptr(), (*data).user.as_ptr(), &conversation, &mut handle);
        if code != SUCCESS || handle.is_null() {
            return Err("The password can't be checked: PAM doesn't start.".into());
        }
        let code = pam_authenticate(handle, 0);
        let reason = pam_strerror(handle, code);
        let reason = if reason.is_null() { String::new() } else { CStr::from_ptr(reason).to_string_lossy().into_owned() };
        if code == SUCCESS {
            // Renews tickets such as Kerberos'. Not having any is fine.
            pam_setcred(handle, REFRESH_CRED);
        }
        pam_end(handle, code | if code == SUCCESS { 0 } else { SILENT });
        (code, reason)
    };
    let Talk { password, said, .. } = *talk;
    wipe(password.into_bytes());
    let said = said.into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" ");
    match code {
        SUCCESS => Ok(()),
        _ if !said.is_empty() => Err(said),
        AUTH_ERR => Err(wrong()),
        _ => Err(format!("The password can't be checked: {reason}")),
    }
}

/// Don't leave the password lying around in memory.
pub fn wipe(mut bytes: Vec<u8>) {
    for byte in &mut bytes {
        // SAFETY: a valid reference into the vector. Volatile, so that it isn't optimized away.
        unsafe { ptr::write_volatile(byte, 0) };
    }
}

/// (user name, real name) of whoever runs this
pub fn me() -> Option<(String, String)> {
    // SAFETY: getpwuid returns null or a record that stays valid until the next call. No other thread runs yet.
    unsafe {
        let entry = libc::getpwuid(libc::getuid());
        if entry.is_null() {
            return None;
        }
        let text = |p: *const c_char| if p.is_null() { String::new() } else { CStr::from_ptr(p).to_string_lossy().into_owned() };
        let name = text((*entry).pw_name);
        let real = text((*entry).pw_gecos).split(',').next().unwrap_or("").trim().to_owned();
        Some((name.clone(), if real.is_empty() { name } else { real }))
    }
}
