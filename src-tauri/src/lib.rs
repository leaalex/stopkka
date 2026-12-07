use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use tauri::webview::{NewWindowFeatures, NewWindowResponse};
use tauri::{
    AppHandle, LogicalSize, Manager, RunEvent, Size, State, Url, WebviewUrl, WebviewWindow,
    WebviewWindowBuilder, WindowEvent,
};
use tauri_plugin_opener::OpenerExt;

mod dock;
mod icons;

const CHROME_UA: &str = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/142.0.0.0 Safari/537.36";
const LAUNCHER_LABEL: &str = "launcher";
const LAUNCHER_ICON: &[u8] = include_bytes!("../icons/launcher.png");

static QUITTING: AtomicBool = AtomicBool::new(false);
static POPUP_SEQ: AtomicU32 = AtomicU32::new(1);

struct Apps {
    path: PathBuf,
    entries: Mutex<Vec<AppEntry>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct AppEntry {
    id: String,
    name: String,
    url: String,
    width: f64,
    height: f64,
    zoom: f64,
    hide_on_close: bool,
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            let path = apps_path(app.handle())?;
            let entries = load_or_seed(&path)?;
            app.manage(Apps {
                path: path.clone(),
                entries: Mutex::new(entries.clone()),
            });

            if let Some(id) = requested_site() {
                let Some(entry) = entries.iter().find(|item| item.id == id) else {
                    return Err(format!("Приложение {id} не найдено").into());
                };
                dock::set_process_name(&entry.name);
                let icon_dir = path.parent().unwrap_or(path.as_path()).join("icons");
                let icon = icons::ensure(&icon_dir, &entry.id, &entry.url);
                dock::set_dock_icon(icon.as_deref().unwrap_or(LAUNCHER_ICON));
                open_site(app.handle(), entry)?;
                watch_sign_out(app.handle().clone(), path, entry.id.clone());
                return Ok(());
            }

            dock::set_process_name("Стопка");
            dock::set_dock_icon(LAUNCHER_ICON);
            let window = WebviewWindowBuilder::new(
                app,
                LAUNCHER_LABEL,
                WebviewUrl::App("index.html".into()),
            )
                    .title("Стопка")
            .inner_size(420.0, 640.0)
            .min_inner_size(360.0, 480.0)
            .resizable(true)
            .build()?;
            bind_hide(&window);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            list_apps,
            add_app,
            update_app,
            remove_app,
            open_app,
            sign_out_app,
            app_icons
        ])
        .build(tauri::generate_context!())
        .expect("error while building Jazz shell")
        .run(|app, event| {
            if let RunEvent::Ready | RunEvent::Reopen { .. } = &event {
                dock::reapply_dock_icon();
            }
            if let RunEvent::ExitRequested { .. } = event {
                QUITTING.store(true, Ordering::Relaxed);
            }
            if let RunEvent::Reopen { .. } = event {
                let window = app.get_webview_window(LAUNCHER_LABEL).or_else(|| {
                    app.webview_windows()
                        .into_iter()
                        .find_map(|(label, window)| {
                            (!label.starts_with("popup-")).then_some(window)
                        })
                });
                if let Some(window) = window {
                    let _ = window.show();
                    let _ = window.unminimize();
                    let _ = window.set_focus();
                }
            }
        });
}

#[tauri::command]
fn list_apps(state: State<'_, Apps>) -> Result<Vec<AppEntry>, String> {
    let entries = state.entries.lock().map_err(|err| err.to_string())?;
    Ok(entries.clone())
}

#[tauri::command]
fn add_app(
    state: State<'_, Apps>,
    name: String,
    url: String,
    width: f64,
    height: f64,
    zoom: f64,
    hide_on_close: bool,
) -> Result<(), String> {
    let (name, url, width, height, zoom) = validate(&name, &url, width, height, zoom)?;
    let entry = AppEntry {
        id: new_id(),
        name,
        url,
        width,
        height,
        zoom,
        hide_on_close,
    };
    let mut entries = state.entries.lock().map_err(|err| err.to_string())?;
    entries.push(entry);
    save(&state.path, &entries)
}

#[tauri::command]
fn update_app(
    app: AppHandle,
    state: State<'_, Apps>,
    id: String,
    name: String,
    url: String,
    width: f64,
    height: f64,
    zoom: f64,
    hide_on_close: bool,
) -> Result<(), String> {
    let (name, url, width, height, zoom) = validate(&name, &url, width, height, zoom)?;
    let updated = {
        let mut entries = state.entries.lock().map_err(|err| err.to_string())?;
        let Some(entry) = entries.iter_mut().find(|item| item.id == id) else {
            return Err("Приложение не найдено".into());
        };
        entry.name = name;
        entry.url = url;
        entry.width = width;
        entry.height = height;
        entry.zoom = zoom;
        entry.hide_on_close = hide_on_close;
        let updated = entry.clone();
        save(&state.path, &entries)?;
        updated
    };
    if let Some(window) = app.get_webview_window(&id) {
        window
            .set_title(&updated.name)
            .map_err(|err| err.to_string())?;
        window
            .set_size(Size::Logical(LogicalSize::new(
                updated.width,
                updated.height,
            )))
            .map_err(|err| err.to_string())?;
        window
            .set_zoom(updated.zoom)
            .map_err(|err| err.to_string())?;
    }
    Ok(())
}

#[tauri::command]
fn remove_app(app: AppHandle, state: State<'_, Apps>, id: String) -> Result<(), String> {
    {
        let mut entries = state.entries.lock().map_err(|err| err.to_string())?;
        let before = entries.len();
        entries.retain(|item| item.id != id);
        if entries.len() == before {
            return Err("Приложение не найдено".into());
        }
        save(&state.path, &entries)?;
    }
    if let Some(window) = app.get_webview_window(&id) {
        window.destroy().map_err(|err| err.to_string())?;
    }
    Ok(())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct AppIcon {
    id: String,
    icon: Option<String>,
}

#[tauri::command]
fn app_icons(state: State<'_, Apps>) -> Result<Vec<AppIcon>, String> {
    let entries = state.entries.lock().map_err(|err| err.to_string())?.clone();
    let Some(dir) = state.path.parent().map(|parent| parent.join("icons")) else {
        return Ok(Vec::new());
    };
    Ok(entries
        .into_iter()
        .map(|entry| {
            let icon = icons::ensure(&dir, &entry.id, &entry.url).map(|png| icons::data_url(&png));
            AppIcon { id: entry.id, icon }
        })
        .collect())
}

#[tauri::command]
async fn sign_out_app(app: AppHandle, state: State<'_, Apps>, id: String) -> Result<(), String> {
    let entry = find_entry(&state, &id)?;
    if alive_pid(state.path.parent().unwrap_or(state.path.as_path()), &id).is_some() {
        let _ = std::fs::write(sign_out_flag(&state.path, &id), b"1");
        return Ok(());
    }
    clear_site_session(&app, &entry)
}

fn clear_site_session(app: &AppHandle, entry: &AppEntry) -> Result<(), String> {
    let hosts = hosts_for(entry)?;
    if let Some(store) = app
        .get_webview_window(LAUNCHER_LABEL)
        .or_else(|| app.get_webview_window(&entry.id))
    {
        let cookies = store.cookies().map_err(|err| err.to_string())?;
        for cookie in cookies {
            let domain = cookie.domain().unwrap_or("");
            if cookie_belongs(domain, &hosts) {
                store.delete_cookie(cookie).map_err(|err| err.to_string())?;
            }
        }
    }
    if let Some(site) = app.get_webview_window(&entry.id) {
        let _ = site.eval("try{localStorage.clear();sessionStorage.clear()}catch(e){}");
        if let Ok(url) = entry.url.parse() {
            let _ = site.navigate(url);
        }
    }
    Ok(())
}

fn find_entry(state: &Apps, id: &str) -> Result<AppEntry, String> {
    let entries = state.entries.lock().map_err(|err| err.to_string())?;
    entries
        .iter()
        .find(|item| item.id == id)
        .cloned()
        .ok_or_else(|| "Приложение не найдено".to_string())
}

fn cookie_belongs(domain: &str, hosts: &[String]) -> bool {
    let domain = domain.trim_start_matches('.').to_ascii_lowercase();
    if domain.is_empty() {
        return false;
    }
    hosts
        .iter()
        .any(|root| host_is(&domain, root) || host_is(root, &domain))
}

#[tauri::command]
fn open_app(state: State<'_, Apps>, id: String) -> Result<(), String> {
    let _entry = find_entry(&state, &id)?;
    let dir = state.path.parent().unwrap_or(state.path.as_path());
    if let Some(pid) = alive_pid(dir, &id) {
        focus_pid(pid)?;
        return Ok(());
    }
    let exe = std::env::current_exe().map_err(|err| err.to_string())?;
    let child = std::process::Command::new(exe)
        .arg("--site")
        .arg(&id)
        .spawn()
        .map_err(|err| err.to_string())?;
    write_pid(dir, &id, child.id())
}

fn open_site(app: &AppHandle, entry: &AppEntry) -> Result<(), String> {
    if let Some(window) = app.get_webview_window(&entry.id) {
        window.show().map_err(|err| err.to_string())?;
        window.unminimize().map_err(|err| err.to_string())?;
        window.set_focus().map_err(|err| err.to_string())?;
        return Ok(());
    }

    let url: Url = entry
        .url
        .parse()
        .map_err(|_| "Некорректный адрес".to_string())?;
    let window = with_policies(
        with_loader(
            WebviewWindowBuilder::new(app, &entry.id, WebviewUrl::External(url))
                .title(&entry.name)
                .inner_size(entry.width, entry.height)
                .resizable(true)
                .user_agent(CHROME_UA),
        ),
        app.clone(),
        hosts_for(entry)?,
        entry.name.clone(),
    )
    .build()
    .map_err(|err| err.to_string())?;

    bind_site_close(&window, app.clone(), entry.id.clone());
    window.set_zoom(entry.zoom).map_err(|err| err.to_string())?;
    Ok(())
}

fn with_loader<'a, M>(
    builder: WebviewWindowBuilder<'a, tauri::Wry, M>,
) -> WebviewWindowBuilder<'a, tauri::Wry, M>
where
    M: Manager<tauri::Wry> + 'static,
{
    builder
        .background_color(tauri::utils::config::Color(28, 28, 30, 255))
        .initialization_script(include_str!("loader.js"))
}

fn with_policies<'a, M>(
    builder: WebviewWindowBuilder<'a, tauri::Wry, M>,
    app: AppHandle,
    hosts: Vec<String>,
    title: String,
) -> WebviewWindowBuilder<'a, tauri::Wry, M>
where
    M: Manager<tauri::Wry> + 'static,
{
    let app_for_navigation = app.clone();
    let hosts_for_navigation = hosts.clone();
    let app_for_windows = app;
    let hosts_for_windows = hosts;
    let title_for_windows = title;
    builder
        .on_navigation(move |url| on_navigation(&app_for_navigation, url, &hosts_for_navigation))
        .on_new_window(move |url, features| {
            on_new_window(
                &app_for_windows,
                url,
                features,
                &hosts_for_windows,
                &title_for_windows,
            )
        })
}

fn on_navigation(app: &AppHandle, url: &Url, hosts: &[String]) -> bool {
    if is_allowed(url, hosts) {
        true
    } else {
        eprintln!("jazz-shell: external navigation {url}");
        open_external(app, url);
        false
    }
}

fn on_new_window(
    app: &AppHandle,
    url: Url,
    features: NewWindowFeatures,
    hosts: &[String],
    title: &str,
) -> NewWindowResponse<tauri::Wry> {
    if !is_allowed(&url, hosts) {
        eprintln!("jazz-shell: external popup {url}");
        open_external(app, &url);
        return NewWindowResponse::Deny;
    }

    let label = format!("popup-{}", POPUP_SEQ.fetch_add(1, Ordering::Relaxed));
    let builder = with_policies(
        with_loader(
            WebviewWindowBuilder::new(app, &label, WebviewUrl::External(blank_url()))
                .window_features(features)
                .title(title),
        ),
        app.clone(),
        hosts.to_vec(),
        title.to_string(),
    );

    match builder.build() {
        Ok(window) => NewWindowResponse::Create { window },
        Err(err) => {
            eprintln!("jazz-shell: failed to open popup {url}: {err}");
            NewWindowResponse::Deny
        }
    }
}

fn bind_hide(window: &WebviewWindow) {
    let window_for_hide = window.clone();
    window.on_window_event(move |event| {
        if let WindowEvent::CloseRequested { api, .. } = event {
            if !QUITTING.load(Ordering::Relaxed) {
                api.prevent_close();
                let _ = window_for_hide.hide();
            }
        }
    });
}

fn bind_site_close(window: &WebviewWindow, app: AppHandle, id: String) {
    let window_for_hide = window.clone();
    window.on_window_event(move |event| {
        if let WindowEvent::CloseRequested { api, .. } = event {
            if QUITTING.load(Ordering::Relaxed) {
                return;
            }
            let hide = app
                .try_state::<Apps>()
                .and_then(|state| {
                    state.entries.lock().ok().and_then(|entries| {
                        entries
                            .iter()
                            .find(|item| item.id == id)
                            .map(|item| item.hide_on_close)
                    })
                })
                .unwrap_or(true);
            if hide {
                api.prevent_close();
                let _ = window_for_hide.hide();
            }
        }
    });
}

fn is_allowed(url: &Url, hosts: &[String]) -> bool {
    match url.scheme() {
        "about" => url.as_str() == "about:blank",
        "http" | "https" => url.host_str().is_some_and(|host| {
            let host = host.to_ascii_lowercase();
            hosts.iter().any(|root| host_is(&host, root))
        }),
        _ => false,
    }
}

fn hosts_for(entry: &AppEntry) -> Result<Vec<String>, String> {
    let url: Url = entry
        .url
        .parse()
        .map_err(|_| "Некорректный адрес".to_string())?;
    let host = url
        .host_str()
        .ok_or_else(|| "В адресе нет хоста".to_string())?
        .to_ascii_lowercase();
    let mut hosts = vec![host.clone()];
    if let Some(root) = registrable_root(&host) {
        if !hosts.iter().any(|item| item == &root) {
            hosts.push(root);
        }
    }
    if host_is(&host, "salutejazz.ru") || host_is(&host, "jazz.sber.ru") {
        for extra in ["sber.ru", "sberbank.ru", "sberid.ru"] {
            if !hosts.iter().any(|item| item == extra) {
                hosts.push(extra.to_string());
            }
        }
    }
    Ok(hosts)
}

fn host_is(host: &str, root: &str) -> bool {
    host == root || host.ends_with(&format!(".{root}"))
}

fn registrable_root(host: &str) -> Option<String> {
    let parts: Vec<&str> = host.split('.').filter(|part| !part.is_empty()).collect();
    if parts.len() < 2 {
        return None;
    }
    Some(format!(
        "{}.{}",
        parts[parts.len() - 2],
        parts[parts.len() - 1]
    ))
}

fn open_external(app: &AppHandle, url: &Url) {
    if let Err(err) = app.opener().open_url(url.as_str(), None::<&str>) {
        eprintln!("jazz-shell: failed to open {url} in the system browser: {err}");
    }
}

fn apps_path(app: &AppHandle) -> Result<PathBuf, Box<dyn std::error::Error>> {
    let mut path = app.path().app_config_dir()?;
    std::fs::create_dir_all(&path)?;
    path.push("apps.json");
    Ok(path)
}

fn load_or_seed(path: &Path) -> Result<Vec<AppEntry>, Box<dyn std::error::Error>> {
    if !path.exists() {
        let entries = vec![jazz_entry()];
        save(path, &entries)?;
        return Ok(entries);
    }
    let text = std::fs::read_to_string(path)?;
    Ok(serde_json::from_str(&text)?)
}

fn save(path: &Path, entries: &[AppEntry]) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|err| err.to_string())?;
    }
    let json = serde_json::to_string_pretty(entries).map_err(|err| err.to_string())?;
    std::fs::write(path, json).map_err(|err| err.to_string())
}

fn jazz_entry() -> AppEntry {
    AppEntry {
        id: "jazz".into(),
        name: "Jazz".into(),
        url: "https://salutejazz.ru".into(),
        width: 1280.0,
        height: 800.0,
        zoom: 1.0,
        hide_on_close: true,
    }
}

fn new_id() -> String {
    let millis = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis())
        .unwrap_or(0);
    format!("site-{millis}")
}

fn validate(
    name: &str,
    url: &str,
    width: f64,
    height: f64,
    zoom: f64,
) -> Result<(String, String, f64, f64, f64), String> {
    let name = name.trim();
    if name.is_empty() || name.chars().count() > 80 {
        return Err("Имя должно быть от 1 до 80 символов".into());
    }
    let url = url.trim();
    let parsed: Url = url
        .parse()
        .map_err(|_| "Адрес должен начинаться с http:// или https://".to_string())?;
    if (parsed.scheme() != "http" && parsed.scheme() != "https") || parsed.host_str().is_none() {
        return Err("Адрес должен начинаться с http:// или https://".into());
    }
    if !(320.0..=3840.0).contains(&width) || !(240.0..=2160.0).contains(&height) {
        return Err("Ширина от 320 до 3840, высота от 240 до 2160".into());
    }
    if !(0.5..=3.0).contains(&zoom) {
        return Err("Масштаб от 0.5 до 3".into());
    }
    Ok((name.to_string(), url.to_string(), width, height, zoom))
}

fn blank_url() -> Url {
    "about:blank".parse().expect("about:blank")
}

fn requested_site() -> Option<String> {
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        if arg == "--site" {
            return args.next();
        }
    }
    None
}

fn run_dir(config: &Path) -> PathBuf {
    config.join("run")
}

fn pid_path(config: &Path, id: &str) -> PathBuf {
    run_dir(config).join(format!("{id}.pid"))
}

fn sign_out_flag(apps_file: &Path, id: &str) -> PathBuf {
    let config = apps_file.parent().unwrap_or(apps_file);
    run_dir(config).join(format!("{id}.signout"))
}

fn write_pid(config: &Path, id: &str, pid: u32) -> Result<(), String> {
    let dir = run_dir(config);
    std::fs::create_dir_all(&dir).map_err(|err| err.to_string())?;
    std::fs::write(pid_path(config, id), pid.to_string()).map_err(|err| err.to_string())
}

fn alive_pid(config: &Path, id: &str) -> Option<u32> {
    let pid = std::fs::read_to_string(pid_path(config, id)).ok()?;
    let pid = pid.trim().parse::<u32>().ok()?;
    let alive = std::process::Command::new("kill")
        .args(["-0", &pid.to_string()])
        .status()
        .ok()?
        .success();
    alive.then_some(pid)
}

fn focus_pid(pid: u32) -> Result<(), String> {
    let script = format!(
        "tell application \"System Events\" to set frontmost of (first process whose unix id is {pid}) to true"
    );
    let status = std::process::Command::new("osascript")
        .args(["-e", &script])
        .status()
        .map_err(|err| err.to_string())?;
    if status.success() {
        Ok(())
    } else {
        Err("Не удалось показать окно приложения".into())
    }
}

fn watch_sign_out(app: AppHandle, apps_file: PathBuf, id: String) {
    std::thread::spawn(move || {
        let flag = sign_out_flag(&apps_file, &id);
        loop {
            std::thread::sleep(std::time::Duration::from_millis(700));
            if !flag.exists() {
                continue;
            }
            let _ = std::fs::remove_file(&flag);
            let app_for_ui = app.clone();
            let id_for_ui = id.clone();
            let _ = app.run_on_main_thread(move || {
                let Some(apps) = app_for_ui.try_state::<Apps>() else {
                    return;
                };
                let Ok(entry) = find_entry(&apps, &id_for_ui) else {
                    return;
                };
                let _ = clear_site_session(&app_for_ui, &entry);
            });
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn jazz_allows_sber_login_hosts() {
        let hosts = hosts_for(&jazz_entry()).unwrap();
        assert!(hosts.iter().any(|host| host == "salutejazz.ru"));
        assert!(hosts.iter().any(|host| host == "sber.ru"));
        assert!(hosts.iter().any(|host| host == "sberbank.ru"));
        assert!(hosts.iter().any(|host| host == "sberid.ru"));
        assert!(is_allowed(
            &"https://id.sber.ru/login".parse().unwrap(),
            &hosts
        ));
        assert!(!is_allowed(&"https://example.com".parse().unwrap(), &hosts));
    }

    #[test]
    fn other_site_stays_on_its_host() {
        let entry = AppEntry {
            id: "site-1".into(),
            name: "Example".into(),
            url: "https://example.com/start".into(),
            width: 1280.0,
            height: 800.0,
            zoom: 1.0,
            hide_on_close: false,
        };
        let hosts = hosts_for(&entry).unwrap();
        assert_eq!(hosts, vec!["example.com".to_string()]);
        assert!(is_allowed(
            &"https://www.example.com".parse().unwrap(),
            &hosts
        ));
        assert!(!is_allowed(&"https://example.org".parse().unwrap(), &hosts));
    }

    #[test]
    fn yandex_disk_may_redirect_inside_yandex() {
        let entry = AppEntry {
            id: "site-disk".into(),
            name: "Диск".into(),
            url: "https://disk.360.yandex.ru/client/disk".into(),
            width: 1280.0,
            height: 800.0,
            zoom: 1.0,
            hide_on_close: true,
        };
        let hosts = hosts_for(&entry).unwrap();
        assert!(is_allowed(
            &"https://disk.yandex.ru/client/disk".parse().unwrap(),
            &hosts
        ));
        assert!(is_allowed(
            &"https://passport.yandex.ru/auth".parse().unwrap(),
            &hosts
        ));
        assert!(!is_allowed(&"https://example.com".parse().unwrap(), &hosts));
    }

    #[test]
    fn sign_out_matches_only_the_site_domain() {
        let hosts = vec!["yandex.ru".to_string(), "disk.360.yandex.ru".to_string()];
        assert!(cookie_belongs(".yandex.ru", &hosts));
        assert!(cookie_belongs("passport.yandex.ru", &hosts));
        assert!(!cookie_belongs(".salutejazz.ru", &hosts));
    }

    #[test]
    fn rejects_non_http_address() {
        assert!(validate("Jazz", "ftp://salutejazz.ru", 1280.0, 800.0, 1.0).is_err());
    }
}
