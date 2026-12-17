//! Icon vẽ tay của nút ẩn / hiện header và footer, và nút menu (cùng dạng với icons.rs).

pub const ICONS: &[(&str, &str)] = &[
    ("jarvis-chrome-hide-symbolic", r##"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24"><path fill="#2e3436" d="M3 3h18v2H3z M3 19h18v2H3z M7 7h10l-5 4.6z M7 17h10l-5-4.6z"/></svg>"##),
    ("jarvis-chrome-show-symbolic", r##"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24"><path fill="#2e3436" d="M3 3h18v2H3z M3 19h18v2H3z M7 11h10l-5-4.6z M7 13h10l-5 4.6z"/></svg>"##),
    ("jarvis-menu-symbolic", r##"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24"><path fill="#2e3436" d="M4 5.5h16v2H4z M4 11h16v2H4z M4 16.5h16v2H4z"/></svg>"##),
];
