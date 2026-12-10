//! 系统托盘（ADR-0042）。
//!
//! 托盘常驻：关闭主窗口只是隐藏，进程继续在后台；只有托盘菜单「退出」才结束进程。
//! 菜单项固定三项 —— 显示主窗口 / 锁定保险箱 / 退出。左键单击托盘图标显示主窗口，
//! 右键弹出菜单。
//!
//! 没有托盘（创建失败）时关闭窗口仍按旧行为退出，避免隐藏后无处唤回。

#![cfg(target_os = "windows")]

use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, Wry};

use crate::{AppState, TrayLanguage, VAULT_LOCKED};

pub const TRAY_ID: &str = "private-vault-tray";
const MENU_SHOW: &str = "tray-show";
const MENU_LOCK: &str = "tray-lock";
const MENU_QUIT: &str = "tray-quit";

/// 托盘文案（zh / en）；语言由前端在启动与切换时推给 Rust（`set_tray_language`）。
fn labels(language: TrayLanguage) -> [&'static str; 3] {
    match language {
        TrayLanguage::En => ["Show Private Vault", "Lock vault", "Quit"],
        TrayLanguage::Zh => ["显示主窗口", "锁定保险箱", "退出"],
    }
}

pub fn install(app: &AppHandle) -> tauri::Result<()> {
    let menu = build_menu(app)?;
    let mut builder = TrayIconBuilder::with_id(TRAY_ID)
        .menu(&menu)
        .tooltip("Private Vault")
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id().as_ref() {
            MENU_SHOW => show_main(app),
            MENU_LOCK => lock_from_tray(app),
            MENU_QUIT => quit(app),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                show_main(tray.app_handle());
            }
        });
    if let Some(icon) = app.default_window_icon().cloned() {
        builder = builder.icon(icon);
    }
    builder.build(app)?;
    Ok(())
}

/// 语言切换后重建菜单文案；托盘不存在时静默跳过。
pub fn refresh_menu(app: &AppHandle) -> tauri::Result<()> {
    if let Some(tray) = app.tray_by_id(TRAY_ID) {
        tray.set_menu(Some(build_menu(app)?))?;
    }
    Ok(())
}

fn build_menu(app: &AppHandle) -> tauri::Result<Menu<Wry>> {
    let [show, lock, quit] = labels(app.state::<AppState>().tray_language());
    let show = MenuItem::with_id(app, MENU_SHOW, show, true, None::<&str>)?;
    let lock = MenuItem::with_id(app, MENU_LOCK, lock, true, None::<&str>)?;
    let quit = MenuItem::with_id(app, MENU_QUIT, quit, true, None::<&str>)?;
    Menu::with_items(app, &[&show, &lock, &quit])
}

fn show_main(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
}

/// 托盘里的「锁定保险箱」：与 `lock_vault` 命令等效（锁定即关闭播放器与查看器）。
fn lock_from_tray(app: &AppHandle) {
    if app.state::<AppState>().lock_vault().is_ok() {
        crate::viewer::close_all(app);
        let _ = app.emit(VAULT_LOCKED, ());
    }
}

/// 唯一真正的退出入口：先锁定并清密钥，再结束进程。
fn quit(app: &AppHandle) {
    let state = app.state::<AppState>();
    state.mark_exiting();
    let _ = state.lock_vault();
    crate::viewer::close_all(app);
    app.exit(0);
}
