#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod apps;
mod clean;
mod diag;
mod discord;
mod frameless;
mod game;
mod gpu;
mod guard;
mod kaspersky;
mod mc;
mod net;
mod remote;
mod startup;
mod store;
mod tweaks;
mod update;
mod util;
mod vt;

use serde_json::{json, Value};
use tauri::{Emitter, Manager};
use util::Res;

type Out = Res<Value>;

fn emitter(app: &tauri::AppHandle, topic: &'static str) -> impl Fn(Value) {
    let app = app.clone();
    move |v| {
        remote::push(topic, &v);
        let _ = app.emit(topic, v);
    }
}

fn presentmon(app: &tauri::AppHandle) -> Res<std::path::PathBuf> {
    Ok(app.path().resource_dir().map_err(util::es)?.join("resources").join("PresentMon.exe"))
}

#[tauri::command(async)]
fn live() -> Value {
    let mut v = diag::live();
    v["session"] = game::status();
    v
}
#[tauri::command(async)]
fn live_fps(app: tauri::AppHandle) -> Out {
    Ok(game::live_fps(&presentmon(&app)?))
}
#[tauri::command(async)]
fn top_processes() -> Value {
    json!(diag::top())
}
#[tauri::command(async)]
fn diagnose() -> Value {
    diag::scan()
}

#[tauri::command(async)]
fn tweak_list() -> Value {
    json!(tweaks::list())
}
#[tauri::command(async)]
fn tweak_set(id: String, on: bool) -> Res<()> {
    if id == gpu::BACKUP && !on {
        return gpu::undo();
    }
    let t = tweaks::find(&id)?;
    if on { tweaks::apply(t) } else { tweaks::undo(t) }
}
#[tauri::command(async)]
fn tweak_recommended() -> Value {
    let (mut ok, mut errs, mut reboot) = (vec![], vec![], false);
    for t in tweaks::CATALOG.iter().filter(|t| t.recommended && !t.ops.iter().all(|o| o.active())) {
        match tweaks::apply(t) {
            Ok(_) => {
                ok.push(&t.title);
                reboot |= t.reboot;
            }
            Err(e) => errs.push(format!("{}: {e}", t.title)),
        }
    }
    json!({"applied": ok, "errors": errs, "reboot": reboot})
}
#[tauri::command(async)]
fn restore_point() -> Res<()> {
    apps::restore_point()
}

#[tauri::command(async)]
fn clean_scan() -> Value {
    json!(clean::scan())
}
#[tauri::command(async)]
fn clean_run(ids: Vec<String>) -> Value {
    clean::clean(&ids)
}
#[tauri::command(async)]
fn big_files() -> Value {
    json!(clean::big_files())
}
#[tauri::command(async)]
fn trash(path: String) -> Res<()> {
    clean::trash(&path)
}
#[tauri::command(async)]
fn reveal(path: String) -> Res<()> {
    // Virgül ve tırnak explorer'ın parametre ayırıcısıdır; yalnızca var olan dosya için ve tırnak içinde çağır.
    use std::os::windows::process::CommandExt;
    if path.contains('"') || !std::path::Path::new(&path).exists() {
        return Err("Dosya bulunamadı.".into());
    }
    std::process::Command::new(std::path::PathBuf::from(util::env("SystemRoot")).join("explorer.exe"))
        .raw_arg(format!("/select,\"{path}\"")).spawn().map(|_| ()).map_err(util::es)
}

#[tauri::command(async)]
fn app_list() -> Out {
    apps::list()
}
#[tauri::command(async)]
fn app_remove(id: String) -> Res<()> {
    apps::remove(&id)
}
#[tauri::command(async)]
fn app_restore(id: String) -> Res<String> {
    apps::restore(&id)
}
#[tauri::command(async)]
fn startup_list() -> Value {
    json!(startup::list())
}
#[tauri::command(async)]
fn startup_set(id: String, on: bool) -> Res<()> {
    startup::set(&id, on)
}

#[tauri::command(async)]
fn kav_status() -> Value {
    kaspersky::status()
}
#[tauri::command(async)]
fn kav_scan(app: tauri::AppHandle, kind: String, path: String) -> Out {
    let treat = store::settings().kav_action == "treat";
    kaspersky::scan(&kind, &path, treat, &emitter(&app, "kav"))
}
#[tauri::command(async)]
fn kav_update(app: tauri::AppHandle) -> Out {
    kaspersky::update(&emitter(&app, "kav"))
}
#[tauri::command(async)]
fn kav_cancel() -> Res<()> {
    kaspersky::cancel()
}

#[tauri::command(async)]
fn vt_key(key: String) -> Res<()> {
    vt::set_key(&key)
}
#[tauri::command(async)]
fn vt_file(app: tauri::AppHandle, path: String) -> Out {
    vt::check_file(&path, &emitter(&app, "vt"))
}
#[tauri::command(async)]
fn vt_upload(app: tauri::AppHandle, path: String) -> Out {
    vt::upload(&path, &emitter(&app, "vt"))
}
#[tauri::command(async)]
fn vt_url(app: tauri::AppHandle, url: String) -> Out {
    vt::check_url(&url, &emitter(&app, "vt"))
}

#[tauri::command(async)]
fn pick(folder: bool, exe: bool) -> Option<String> {
    let mut d = rfd::FileDialog::new();
    if exe {
        d = d.add_filter("Program", &["exe"]);
    }
    if folder { d.pick_folder() } else { d.pick_file() }.map(|p| p.to_string_lossy().to_string())
}

#[tauri::command(async)]
fn windows_list() -> Value {
    json!(frameless::list())
}
#[tauri::command(async)]
fn frameless_set(enabled: bool, scope: String, style: String, reveal: bool) -> Res<()> {
    store::update_settings(|s| {
        s.frameless.enabled = enabled;
        s.frameless.scope = scope;
        s.frameless.style = style;
        s.frameless.reveal = reveal;
    })?;
    frameless::apply_settings();
    Ok(())
}
#[tauri::command(async)]
fn frameless_rule(exe: String, rule: Option<String>) -> Res<()> {
    let exe = exe.to_lowercase();
    store::update_settings(|s| {
        match rule.as_deref() {
            Some(r @ ("always" | "never")) => drop(s.frameless.rules.insert(exe, r.into())),
            _ => drop(s.frameless.rules.remove(&exe)),
        }
    })?;
    frameless::apply_settings();
    Ok(())
}

#[tauri::command(async)]
fn frameless_trim(exe: String, px: i32) -> Res<()> {
    store::update_settings(|s| {
        s.frameless.trim.insert(exe.to_lowercase(), px.clamp(-40, 80));
    })?;
    frameless::apply_settings();
    Ok(())
}

#[tauri::command(async)]
fn games() -> Value {
    let s = store::settings();
    let run = game::find_running(&s.games).map(|x| x.0.exe);
    let list: Vec<Value> = s.games.iter().map(|g| {
        let mut v = serde_json::to_value(g).unwrap();
        v["running"] = json!(run.as_deref() == Some(g.exe.as_str()));
        v["gpu"] = json!(!g.path.is_empty() && game::gpu_pref(&g.path));
        v
    }).collect();
    json!({"games": list, "mode": s.game_mode, "guard": s.guard, "watch": guard::summary(), "session": game::status(), "measures": game::measures()})
}
#[tauri::command(async)]
fn game_mode(on: bool) -> Res<()> {
    store::update_settings(|s| s.game_mode = on)
}
#[tauri::command(async)]
fn game_add(path: String) -> Res<()> {
    let p = std::path::Path::new(&path);
    let (Some(exe), Some(name)) = (p.file_name(), p.file_stem()) else { return Err("Geçersiz dosya.".into()) };
    let (exe, name) = (exe.to_string_lossy().to_string(), name.to_string_lossy().to_string());
    if !exe.to_lowercase().ends_with(".exe") {
        return Err("Oyunun .exe dosyasını seç.".into());
    }
    store::update_settings(|s| {
        if !s.games.iter().any(|g| g.exe.eq_ignore_ascii_case(&exe)) {
            // Hile koruması olup olmadığını bilemeyiz: güvenli tarafta kal.
            s.games.push(store::Game { name, exe, path, protected: true });
        }
    })
}
#[tauri::command(async)]
fn game_drop(exe: String) -> Res<()> {
    store::update_settings(|s| s.games.retain(|g| g.exe != exe))
}
#[tauri::command(async)]
fn game_gpu(exe: String, on: bool) -> Res<()> {
    game::set_gpu_pref(&exe, on)
}
#[tauri::command(async)]
fn fps_measure(app: tauri::AppHandle, exe: String, label: String, secs: u32) -> Out {
    let pm = presentmon(&app)?;
    game::measure(&pm, &exe, &label, secs).map(|m| json!(m))
}
#[tauri::command(async)]
fn prove(app: tauri::AppHandle, exe: String) -> Out {
    let pm = presentmon(&app)?;
    game::prove(&pm, &exe, 10, &emitter(&app, "prove"))
}
#[tauri::command(async)]
fn prove_cancel() {
    game::prove_cancel()
}
#[tauri::command(async)]
fn gpu_list() -> Value {
    gpu::list()
}
#[tauri::command(async)]
fn gpu_set(id: String, on: bool) -> Res<()> {
    gpu::set(&id, on)
}
#[tauri::command(async)]
fn gpu_recommended() -> Out {
    gpu::recommended().map(|(a, e)| json!({"applied": a, "errors": e}))
}
#[tauri::command(async)]
fn mc_versions() -> Out {
    mc::versions()
}
#[tauri::command(async)]
fn mc_install(app: tauri::AppHandle, version: String) -> Out {
    mc::install(&version, &emitter(&app, "mc"))
}

#[tauri::command(async)]
fn settings_get() -> Value {
    let s = store::settings();
    json!({"theme": s.theme, "frameless": s.frameless, "game_mode": s.game_mode, "kav_action": s.kav_action, "autostart": s.autostart, "animations": s.animations, "update_auto": s.update_auto, "update_rejected": s.update_rejected, "vt": !s.vt_key.is_empty(), "gpu_undo": store::backup_get(gpu::BACKUP).is_some(), "version": env!("CARGO_PKG_VERSION")})
}
#[tauri::command(async)]
fn settings_set(theme: Option<String>, kav_action: Option<String>, animations: Option<bool>, guard: Option<bool>, update_auto: Option<bool>) -> Res<()> {
    store::update_settings(|s| {
        if let Some(t) = theme.filter(|t| t.len() < 40 && t.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')) {
            s.theme = t;
        }
        if let Some(k) = kav_action.filter(|k| ["report", "treat"].contains(&k.as_str())) {
            s.kav_action = k;
        }
        s.animations = animations.unwrap_or(s.animations);
        s.guard = guard.unwrap_or(s.guard);
        s.update_auto = update_auto.unwrap_or(s.update_auto);
    })
}
#[tauri::command(async)]
fn autostart(on: bool) -> Res<()> {
    let st = util::sys32("schtasks.exe");
    if on {
        let exe = std::env::current_exe().map_err(util::es)?;
        // Yönetici izniyle açılacak görev, herkesin yazabildiği bir klasördeki exe'yi göstermemeli.
        let safe = ["ProgramFiles", "ProgramW6432", "ProgramFiles(x86)"].iter().any(|v| !util::env(v).is_empty() && exe.starts_with(util::env(v)));
        if !safe {
            return Err("Bunun için Anka kurulum dosyasıyla (Program Files'a) kurulmuş olmalı.".into());
        }
        util::run(st, &["/Create", "/TN", "Anka", "/SC", "ONLOGON", "/RL", "HIGHEST", "/F", "/TR", &format!("\"{}\" --tray", exe.display())])?;
    } else if util::run(&st, &["/Query", "/TN", "Anka"]).is_ok() {
        util::run(&st, &["/Delete", "/TN", "Anka", "/F"])?;
    }
    store::update_settings(|s| s.autostart = on)
}
#[tauri::command(async)]
fn history() -> Value {
    json!(store::history())
}
#[tauri::command(async)]
fn update_check(manual: bool) -> Out {
    update::check(manual)
}
#[tauri::command(async)]
fn update_reject(version: String) -> Res<()> {
    store::update_settings(|s| s.update_rejected = version)
}
#[tauri::command(async)]
fn update_install(app: tauri::AppHandle, version: String) -> Res<()> {
    update::install(&version, &emitter(&app, "update"))?;
    quit(&app);
    Ok(())
}
#[tauri::command(async)]
fn net_test(app: tauri::AppHandle) -> Out {
    net::test(&emitter(&app, "net"))
}
#[tauri::command(async)]
fn guard_accept(game: String) -> Res<()> {
    guard::accept(&game)
}
/// Anka'yı ve bütün izlerini kaldırır. `undo`: değiştirilen Windows ve sürücü ayarları da eski hâline dönsün.
#[tauri::command(async)]
fn uninstall(app: tauri::AppHandle, undo: bool) -> Res<()> {
    let un = std::env::current_exe().map_err(util::es)?.with_file_name("uninstall.exe");
    if !un.exists() {
        return Err("Kaldırıcı bulunamadı. Windows Ayarları > Uygulamalar'dan kaldır.".into());
    }
    game::shutdown();
    if undo {
        let errs = tweaks::undo_all();
        if !errs.is_empty() {
            return Err(format!("Bazı ayarlar geri alınamadı, Anka kaldırılmadı:\n{}", errs.join("\n")));
        }
    }
    std::process::Command::new(un).args(["/P", "/DELETEAPPDATA"]).spawn().map_err(util::es)?;
    quit(&app);
    Ok(())
}
#[tauri::command(async)]
fn discord_status() -> Value {
    discord::status()
}
#[tauri::command(async)]
fn discord_login(app: tauri::AppHandle) -> Out {
    let p = discord::login()?;
    show(&app); // tarayıcıdan Anka'ya geri dön
    Ok(p)
}
#[tauri::command(async)]
fn discord_cancel() {
    discord::cancel()
}
#[tauri::command(async)]
fn discord_logout() -> Res<()> {
    discord::logout()
}
#[tauri::command(async)]
fn frameless_report() -> String {
    frameless::report()
}

fn arg<T: serde::de::DeserializeOwned>(a: &Value, k: &str) -> Res<T> {
    serde_json::from_value(a[k].clone()).map_err(|_| format!("eksik bilgi: {k}"))
}

/// Telefondan çağrılabilenler. Listede olmayan her şey reddedilir.
fn remote_call(app: &tauri::AppHandle, cmd: &str, a: Value) -> Out {
    let ok = |r: Res<()>| r.map(|_| Value::Null);
    let app = app.clone();
    match cmd {
        "live" => Ok(live()),
        "live_fps" => live_fps(app),
        "top_processes" => Ok(top_processes()),
        "diagnose" => Ok(diagnose()),
        "tweak_list" => Ok(tweak_list()),
        "tweak_recommended" => Ok(tweak_recommended()),
        "tweak_set" => {
            let id: String = arg(&a, "id")?;
            if id != gpu::BACKUP && tweaks::find(&id)?.risk != "güvenli" {
                return Err("Riskli ayarlar yalnızca bilgisayardan değiştirilebilir.".into());
            }
            ok(tweak_set(id, arg(&a, "on")?))
        }
        "clean_scan" => Ok(clean_scan()),
        "big_files" => Ok(big_files()),
        "startup_list" => Ok(startup_list()),
        "startup_set" => ok(startup_set(arg(&a, "id")?, arg(&a, "on")?)),
        "app_list" => app_list(),
        "kav_status" => Ok(kav_status()),
        "kav_scan" if a["kind"] == "quick" || a["kind"] == "full" => kav_scan(app, arg(&a, "kind")?, String::new()),
        "kav_update" => kav_update(app),
        "kav_cancel" => ok(kav_cancel()),
        "vt_url" => vt_url(app, arg(&a, "url")?),
        "windows_list" => Ok(windows_list()),
        "frameless_set" => ok(frameless_set(arg(&a, "enabled")?, arg(&a, "scope")?, arg(&a, "style")?, arg(&a, "reveal")?)),
        "games" => Ok(games()),
        "game_mode" => ok(game_mode(arg(&a, "on")?)),
        "guard_accept" => ok(guard_accept(arg(&a, "game")?)),
        "fps_measure" => fps_measure(app, arg(&a, "exe")?, arg(&a, "label")?, arg(&a, "secs")?),
        "prove" => prove(app, arg(&a, "exe")?),
        "prove_cancel" => {
            prove_cancel();
            Ok(Value::Null)
        }
        "gpu_list" => Ok(gpu_list()),
        "gpu_set" => ok(gpu_set(arg(&a, "id")?, arg(&a, "on")?)),
        "gpu_recommended" => gpu_recommended(),
        "net_test" => net_test(app),
        "history" => Ok(history()),
        "discord_status" => Ok(discord_status()),
        "settings_get" => Ok(settings_get()),
        "settings_set" => ok(settings_set(None, None, None, a["guard"].as_bool(), None)),
        "update_check" => Ok(Value::Null),
        _ => Err("Bu işlem güvenlik için yalnızca bilgisayardan yapılabilir.".into()),
    }
}
fn remote_on(app: &tauri::AppHandle) -> Res<()> {
    let h = app.clone();
    remote::start(std::sync::Arc::new(move |c, a| remote_call(&h, c, a)))
}
#[tauri::command(async)]
fn remote_status() -> Value {
    remote::status()
}
#[tauri::command(async)]
fn remote_set(app: tauri::AppHandle, on: bool) -> Out {
    if on { remote_on(&app)? } else { remote::stop() }
    store::update_settings(|s| s.remote = on)?;
    store::log("telefon", if on { "Telefon bağlantısı açıldı" } else { "Telefon bağlantısı kapatıldı" }, "", None);
    Ok(remote::status())
}
#[tauri::command(async)]
fn remote_renew() -> Value {
    remote::renew();
    remote::status()
}
/// Arayüz adres değil anahtar gönderir; açılabilecekler burada sabittir.
#[tauri::command(async)]
fn open_known(key: String) -> Res<()> {
    let t = match key.as_str() {
        "ms-settings:display-advanced" | "ms-settings:appsfeatures" => key.as_str(),
        "devmgmt" => "devmgmt.msc",
        "vt-key" => "https://www.virustotal.com/gui/my-apikey",
        "releases" => "https://github.com/jonti4641/Anka-Bilgisayar-Performans/releases",
        "data" => return apps::open(&util::data_dir().to_string_lossy()),
        _ => return Err("Bilinmeyen bağlantı.".into()),
    };
    apps::open(t)
}
#[tauri::command(async)]
fn restart_pc() -> Res<()> {
    util::run(util::sys32("shutdown.exe"), &["/r", "/t", "5"]).map(|_| ())
}

fn stays_in_background() -> bool {
    let s = store::settings();
    s.game_mode || s.frameless.enabled || s.remote
}

fn quit(app: &tauri::AppHandle) {
    game::shutdown();
    frameless::shutdown();
    let _ = kaspersky::cancel();
    remote::stop();
    app.exit(0);
}

#[tauri::command(async)]
fn window_cmd(app: tauri::AppHandle, cmd: String) -> Res<()> {
    let w = app.get_webview_window("main").ok_or("pencere yok")?;
    match cmd.as_str() {
        "min" => w.minimize(),
        "max" => if w.is_maximized().unwrap_or(false) { w.unmaximize() } else { w.maximize() },
        "close" if stays_in_background() => w.hide(),
        "close" | "quit" => {
            quit(&app);
            Ok(())
        }
        _ => Ok(()),
    }
    .map_err(util::es)
}

fn show(app: &tauri::AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
    }
}

fn main() {
    use tauri::menu::{Menu, MenuItem};
    use tauri::tray::{MouseButton, TrayIconBuilder, TrayIconEvent};
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _, _| show(app)))
        .setup(|app| {
            let h = app.handle();
            let menu = Menu::with_items(h, &[&MenuItem::with_id(h, "open", "Anka'yı aç", true, None::<&str>)?, &MenuItem::with_id(h, "quit", "Çık", true, None::<&str>)?])?;
            TrayIconBuilder::new()
                .icon(app.default_window_icon().cloned().ok_or("simge yok")?)
                .tooltip("Anka")
                .menu(&menu)
                .show_menu_on_left_click(false)
                .on_menu_event(|a, e| if e.id == "quit" { quit(a) } else { show(a) })
                .on_tray_icon_event(|t, e| {
                    if let TrayIconEvent::Click { button: MouseButton::Left, .. } = e {
                        show(t.app_handle());
                    }
                })
                .build(app)?;
            if !std::env::args().any(|a| a == "--tray") {
                show(h);
            }
            let pm = app.path().resource_dir()?.join("resources").join("PresentMon.exe");
            game::watch(pm, { let h = h.clone(); move |v| { remote::push("guard", &v); let _ = h.emit("guard", v); } });
            if let Ok(d) = update::staging() {
                let _ = std::fs::remove_dir_all(d); // önceki güncellemeden kalan kurulum dosyası
            }
            frameless::apply_settings();
            if store::settings().remote {
                let _ = remote_on(h); // ağ yoksa sessizce geç, Telefon sayfasından yeniden açılır
            }
            Ok(())
        })
        .on_window_event(|w, e| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = e {
                api.prevent_close();
                if stays_in_background() { drop(w.hide()) } else { quit(w.app_handle()) }
            }
        })
        .invoke_handler(tauri::generate_handler![
            live, top_processes, diagnose, tweak_list, tweak_set, tweak_recommended, restore_point, clean_scan, clean_run, big_files, trash, reveal,
            app_list, app_remove, app_restore, startup_list, startup_set, kav_status, kav_scan, kav_update, kav_cancel, vt_key, vt_file, vt_upload, vt_url,
            pick, windows_list, frameless_set, frameless_rule, frameless_trim, games, game_mode, game_add, game_drop, game_gpu, fps_measure, prove, prove_cancel, gpu_list, gpu_set, gpu_recommended, mc_versions, mc_install,
            settings_get, settings_set, autostart, history, update_check, update_reject, update_install, net_test, live_fps, discord_status, discord_login, discord_cancel, discord_logout, frameless_report, remote_status, remote_set, remote_renew, guard_accept, uninstall, open_known, restart_pc, window_cmd
        ])
        .run(tauri::generate_context!())
        .expect("Anka başlatılamadı");
}
