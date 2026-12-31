//! Tiny English/Turkish string table; the active language is process-wide state.

use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::sync::LazyLock;
use std::sync::atomic::{AtomicU8, Ordering};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lang {
    En,
    Tr,
}

impl Lang {
    pub const ALL: [Lang; 2] = [Lang::En, Lang::Tr];

    pub fn code(self) -> &'static str {
        match self {
            Lang::En => "en",
            Lang::Tr => "tr",
        }
    }

    pub fn native_name(self) -> &'static str {
        match self {
            Lang::En => "English",
            Lang::Tr => "Türkçe",
        }
    }

    fn from_code(code: &str) -> Option<Lang> {
        match code.to_ascii_lowercase().as_str() {
            "en" => Some(Lang::En),
            "tr" => Some(Lang::Tr),
            _ => None,
        }
    }
}

static TABLE: LazyLock<HashMap<&'static str, (&'static str, &'static str)>> = LazyLock::new(|| {
    TRANSLATIONS
        .iter()
        .map(|(key, en, tr)| (*key, (*en, *tr)))
        .collect()
});

static ACTIVE: AtomicU8 = AtomicU8::new(0);

pub fn lang() -> Lang {
    if ACTIVE.load(Ordering::Relaxed) == 1 {
        Lang::Tr
    } else {
        Lang::En
    }
}

pub fn set_lang(lang: Lang) {
    ACTIVE.store(u8::from(lang == Lang::Tr), Ordering::Relaxed);
}

pub fn translation(lang: Lang, key: &str) -> &str {
    match TABLE.get(key) {
        Some(&(en, tr)) => match lang {
            Lang::En => en,
            Lang::Tr => tr,
        },
        None => key,
    }
}

pub fn t(key: &str) -> &str {
    translation(lang(), key)
}

pub fn has(key: &str) -> bool {
    TABLE.contains_key(key)
}

pub fn fill(template: &str, values: &[&str]) -> String {
    let mut text = String::with_capacity(template.len());
    let mut rest = template;
    for value in values {
        let Some(index) = rest.find("{}") else {
            break;
        };
        text.push_str(&rest[..index]);
        text.push_str(value);
        rest = &rest[index + 2..];
    }
    text.push_str(rest);
    text
}

pub fn choose(lang: Lang) {
    set_lang(lang);
    save_preference(lang);
}

pub fn init() {
    set_lang(saved_language().unwrap_or_else(detect_language));
}

fn primary_config_path() -> Option<PathBuf> {
    crate::config::app_dir().map(|dir| dir.join("config.json"))
}

fn legacy_config_path() -> Option<PathBuf> {
    crate::config::legacy_app_dir().map(|dir| dir.join("config.json"))
}

fn saved_language() -> Option<Lang> {
    saved_language_from([primary_config_path(), legacy_config_path()])
}

fn saved_language_from(paths: [Option<PathBuf>; 2]) -> Option<Lang> {
    paths
        .into_iter()
        .flatten()
        .find_map(|path| read_language(&path))
}

fn read_language(path: &std::path::Path) -> Option<Lang> {
    let contents = fs::read_to_string(path).ok()?;
    let json: serde_json::Value = serde_json::from_str(&contents).ok()?;
    Lang::from_code(json.get("lang")?.as_str()?)
}

fn detect_language() -> Lang {
    detect_language_from(
        std::env::var("LC_ALL").ok(),
        std::env::var("LC_MESSAGES").ok(),
        std::env::var("LANG").ok(),
    )
}

fn detect_language_from(
    lc_all: Option<String>,
    lc_messages: Option<String>,
    lang: Option<String>,
) -> Lang {
    let value = [lc_all, lc_messages, lang]
        .into_iter()
        .flatten()
        .find(|value| !value.is_empty())
        .unwrap_or_default();
    let code = value.split(['.', '_']).next().unwrap_or_default();
    Lang::from_code(code).unwrap_or(Lang::En)
}

pub fn save_preference(lang: Lang) {
    if let Some(path) = primary_config_path() {
        save_language_to(&path, lang);
    }
}

fn save_language_to(path: &std::path::Path, lang: Lang) {
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let contents = format!("{{\n  \"lang\": \"{}\"\n}}\n", lang.code());
    let _ = crate::file::write_atomic(path, contents.as_bytes());
}

const TRANSLATIONS: &[(&str, &str, &str)] = &[
    ("tab_analysis", "Analysis", "Analiz"),
    ("tab_services", "Services", "Servisler"),
    ("tab_autostart", "Autostart", "Başlangıç"),
    ("tab_profiles", "Profiles", "Profiller"),
    ("tab_backups", "Backups", "Geri Dönüş"),
    (
        "view_services",
        "Services (.service)",
        "Servisler (.service)",
    ),
    (
        "view_others",
        "Others (socket, target, mount)",
        "Diğerleri (socket, target, mount)",
    ),
    ("view_devices", "Devices (.device)", "Aygıtlar (.device)"),
    ("tui_view_count", "{}/{} {}", "{}/{} {}"),
    (
        "tui_device_not_manageable",
        "Device units cannot be managed from here.",
        "Aygıt birimleri buradan yönetilemez.",
    ),
    ("sub_state", "Sub State", "Alt Durum"),
    ("tui_system", "System", "Sistem"),
    ("sys_os", "OS:", "İşletim Sistemi:"),
    ("sys_kernel", "Kernel:", "Çekirdek:"),
    ("sys_ram", "RAM:", "Bellek:"),
    ("sys_uptime", "Uptime:", "Çalışma Süresi:"),
    ("boot_suresi", "Boot Time", "Açılış Süresi"),
    ("toplam_boot", "Total Boot Time", "Toplam Açılış Süresi"),
    ("comp_firmware", "Firmware", "Ürün Yazılımı (Firmware)"),
    ("comp_loader", "Loader", "Önyükleyici (Loader)"),
    ("comp_kernel", "Kernel", "Çekirdek (Kernel)"),
    (
        "comp_initrd",
        "Initrd (Early Boot)",
        "Başlangıç RAM Diski (Initrd)",
    ),
    ("comp_userspace", "Userspace", "Kullanıcı Alanı (Userspace)"),
    (
        "startup_optimizasyonu",
        "Boot Optimization",
        "Başlangıç Optimizasyonu",
    ),
    (
        "no_optimizable_services",
        "No recommended service to disable; the system is in an optimal state!",
        "Kapatılması önerilen bir servis yok; sistem en iyi durumda!",
    ),
    (
        "tui_slowest_services",
        "Slowest Services",
        "En Yavaş Servisler",
    ),
    (
        "tui_optimize_hint",
        "Press 'o' to disable every recommended service.",
        "Tüm önerilen servisleri kapatmak için 'o' tuşuna basın.",
    ),
    (
        "tui_suggested_services",
        "Recommended services:",
        "Önerilen servisler:",
    ),
    ("tui_second", "s", "sn"),
    ("service_name", "Service", "Servis"),
    ("filter_active", "Active", "Aktif"),
    ("tui_boot_config", "Enabled", "Etkin"),
    ("time", "Time", "Süre"),
    ("tui_type", "Type", "Tür"),
    ("tui_details", "Details", "Detaylar"),
    ("tui_status", "status", "durum"),
    ("tui_type_filter", "type", "tür"),
    ("tui_sort", "sort", "sırala"),
    ("tui_search", "search", "ara"),
    ("tui_search_count", "{} results", "{} sonuç"),
    ("tui_search_count_one", "{} result", "{} sonuç"),
    ("tui_sort_name", "name", "ad"),
    ("tui_sort_time", "boot time", "açılış süresi"),
    ("type_all", "All Types", "Tüm Türler"),
    ("type_suggestion", "Can Be Disabled", "Kapatılabilir"),
    ("type_critical", "Do Not Disable", "Kapatılmamalı"),
    ("type_required", "Required", "Gerekli"),
    ("filter_all", "All States", "Tüm Durumlar"),
    ("filter_inactive", "Inactive", "Pasif"),
    ("filter_disabled", "Disabled", "Devre Dışı"),
    ("filter_masked", "Masked", "Maskeli"),
    ("tui_type_suggestion", "Suggestion", "Öneri"),
    ("tui_type_critical", "Critical", "Kritik"),
    ("tui_type_required", "Required", "Gerekli"),
    ("tui_state_enabled", "enabled", "Etkin"),
    ("tui_state_disabled", "disabled", "Devre Dışı"),
    ("tui_state_failed", "failed", "Başarısız"),
    ("tui_state_static", "static", "Statik"),
    ("tui_state_indirect", "indirect", "Dolaylı"),
    ("tui_state_generated", "generated", "Üretilmiş"),
    ("tui_state_running", "running", "Çalışıyor"),
    ("tui_state_exited", "exited", "Tamamlandı"),
    ("tui_state_dead", "dead", "Durdu"),
    ("tui_state_plugged", "plugged", "Takılı"),
    ("tui_state_mounted", "mounted", "Bağlı"),
    ("tui_state_linked", "linked", "Bağlantılı"),
    ("tui_state_waiting", "waiting", "Bekliyor"),
    ("tui_state_listening", "listening", "Dinliyor"),
    ("tui_state_activating", "activating", "Başlıyor"),
    ("tui_state_deactivating", "deactivating", "Kapanıyor"),
    ("tui_state_reloading", "reloading", "Yenileme"),
    ("tui_state_auto_restart", "auto-restart", "Oto-başlat"),
    ("tui_state_unknown", "unknown", "Bilinmiyor"),
    ("tui_state_alias", "alias", "Takma ad"),
    ("tui_state_transient", "transient", "Geçici"),
    ("tui_state_bad", "bad", "Hatalı"),
    ("tui_state_start", "start", "Başlıyor"),
    ("tui_state_stop", "stop", "Durdurma"),
    ("tui_state_mounting", "mounting", "Bağlanıyor"),
    ("tui_state_unmounting", "unmounting", "Ayrılıyor"),
    ("tui_state_maintenance", "maintenance", "Bakımda"),
    (
        "tui_no_kb_entry",
        "No knowledge-base entry for this service.",
        "Bu servis için bilgi tabanı kaydı bulunamadı.",
    ),
    (
        "tui_no_service_selected",
        "No service selected.",
        "Servis seçilmedi.",
    ),
    (
        "tui_action_enable",
        "Enable at Boot",
        "Açılışta Etkinleştir",
    ),
    (
        "tui_action_enable_start",
        "Enable and Start",
        "Etkinleştir ve Başlat",
    ),
    ("tui_action_disable", "Disable at Boot", "Açılışta Kapat"),
    ("tui_action_start", "Start Now", "Şimdi Başlat"),
    ("tui_action_stop", "Stop Now", "Şimdi Durdur"),
    (
        "tui_action_disable_stop",
        "Disable and Stop",
        "Kapat ve Durdur",
    ),
    ("tui_action_mask", "Mask", "Maskele"),
    ("tui_action_unmask", "Unmask", "Maskeyi Kaldır"),
    (
        "tui_prompt_enable",
        "Enable {} at boot?",
        "{} açılışta etkinleştirilsin mi?",
    ),
    (
        "tui_prompt_enable_start",
        "Enable {} at boot and start it now?",
        "{} açılışta etkinleştirilsin ve şimdi başlatılsın mı?",
    ),
    (
        "tui_prompt_disable",
        "Disable {} at boot?",
        "{} açılışta kapatılsın mı?",
    ),
    (
        "tui_prompt_disable_stop",
        "Disable {} at boot and stop it now?",
        "{} açılışta kapatılsın ve şimdi durdurulsun mu?",
    ),
    (
        "tui_prompt_start",
        "Start {} now?",
        "{} şimdi başlatılsın mı?",
    ),
    (
        "tui_prompt_stop",
        "Stop {} now?",
        "{} şimdi durdurulsun mu?",
    ),
    ("tui_prompt_mask", "Mask {}?", "{} maskelensin mi?"),
    (
        "tui_prompt_unmask",
        "Unmask {}?",
        "{} için maske kaldırılsın mı?",
    ),
    (
        "tui_prompt_bulk",
        "Disable recommended services? ({})",
        "Önerilen servisler kapatılsın mı? ({})",
    ),
    ("tui_prompt_confirm", "Confirm?", "Onayla?"),
    (
        "tui_locked_unit_hint",
        "Boot actions are locked for this unit.",
        "Açılış eylemleri bu birimde kilitli.",
    ),
    ("state", "State", "Durum"),
    ("delay", "Delay", "Gecikme"),
    ("komut", "Command", "Komut"),
    ("tui_enabled", "enabled", "Etkin"),
    ("tui_disabled", "disabled", "Kapalı"),
    ("tui_file", "File", "Dosya"),
    (
        "tui_new_autostart",
        "New Autostart Entry",
        "Yeni Otomatik Başlatma Kaydı",
    ),
    (
        "no_autostart_apps",
        "No startup application found. Press 'n' to add one.",
        "Otomatik başlatılan uygulama yok. Eklemek için 'n' tuşuna basın.",
    ),
    (
        "profiller_title",
        "System Boot Profiles",
        "Sistem Başlangıç Profilleri",
    ),
    ("backup_noktalari", "Restore Points", "Geri Dönüş Noktaları"),
    ("tui_profile", "Profile", "Profil"),
    ("tui_enable_count", "Enable", "Etkinleştir"),
    ("tui_disable_count", "Disable", "Kapat"),
    ("service_count", "services", "servis"),
    (
        "tui_create_backup_hint",
        "No restore point yet. Press 'b' to create one.",
        "Henüz geri dönüş noktası yok. Oluşturmak için 'b' tuşuna basın.",
    ),
    ("tui_plan_enable", "enable", "etkinleştir"),
    ("tui_plan_start", "start", "başlat"),
    ("tui_plan_disable", "disable", "kapat"),
    ("tui_plan_stop", "stop", "durdur"),
    ("tui_plan_unmask", "unmask", "maskeyi kaldır"),
    ("tui_plan_mask", "mask", "maskele"),
    (
        "tui_plan_failed",
        "{} failed: {} (completed: {})",
        "{} başarısız: {} (tamamlanan: {})",
    ),
    ("tui_plan_none", "none", "yok"),
    (
        "user_custom_profilleri",
        "User Custom Profiles",
        "Kullanıcı Özel Profilleri",
    ),
    (
        "no_custom_profiles",
        "No custom profiles found.",
        "Kayıtlı özel profil bulunamadı.",
    ),
    (
        "yeni_custom_profile_btn",
        "Create New Custom Profile",
        "Yeni Özel Profil Oluştur",
    ),
    ("service_kurali", "service rules", "servis kuralı"),
    (
        "yeni_profile_name_girin",
        "Enter new profile name:",
        "Yeni profil adı girin:",
    ),
    ("profile_name_lbl", "Profile Name", "Profil Adı"),
    (
        "profile_name_girin_error",
        "Please enter a profile name.",
        "Lütfen profil adı girin.",
    ),
    (
        "service_kurallari_lbl",
        "Service Rules:",
        "Servis Kuralları:",
    ),
    (
        "service_kurallari_sub",
        "Space cycles: none → enable → disable",
        "Boşluk sırayla: yok → etkinleştir → devre dışı",
    ),
    (
        "profile_rules_required",
        "Select at least one service rule.",
        "En az bir servis kuralı seçin.",
    ),
    (
        "custom_profile_olusturuldu",
        "Custom profile '{}' successfully created.",
        "Özel profil '{}' başarıyla oluşturuldu.",
    ),
    (
        "custom_profile_deleted",
        "Custom profile moved to trash: {}",
        "Özel profil çöp kutusuna taşındı: {}",
    ),
    ("tui_confirm", "Confirm", "Onayla"),
    (
        "tui_confirm_keys",
        "y / Enter to confirm, n / Esc to cancel",
        "Onaylamak için y / Enter, iptal için n / Esc",
    ),
    (
        "tui_password_keys",
        "Enter to run, Esc to cancel",
        "Çalıştırmak için Enter, iptal için Esc",
    ),
    ("tui_delay_prompt", "Delay in seconds:", "Gecikme (saniye):"),
    (
        "tui_delay_keys",
        "↑/↓: 1s    Enter: save    Esc: cancel",
        "↑/↓: 1sn    Enter: kaydet    Esc: iptal",
    ),
    (
        "tui_delay_invalid",
        "Enter the delay as a whole number of seconds.",
        "Gecikmeyi saniye cinsinden tam sayı olarak girin.",
    ),
    ("tui_loading", "Loading...", "Yükleniyor..."),
    ("tui_no_data", "No data available.", "Veri yok."),
    ("tui_too_small", "Terminal too small", "Uçbirim çok küçük"),
    (
        "tui_too_small_size",
        "Size: {}x{}   ({}x{} needed)",
        "Boyut: {}x{}   (en az {}x{})",
    ),
    (
        "tui_too_small_hint",
        "Resize the terminal, or press q to quit",
        "Uçbirimi büyütün ya da çıkmak için q'ya basın",
    ),
    ("tui_running", "Running...", "Çalışıyor..."),
    (
        "tui_busy",
        "A command is already running.",
        "Bir komut zaten çalışıyor.",
    ),
    ("tui_done", "Done.", "Tamamlandı."),
    (
        "tui_worker_failed",
        "Background task failed unexpectedly",
        "Arka plan görevi beklenmedik şekilde başarısız oldu",
    ),
    (
        "tui_enabled_warning",
        "Enabled states could not be read: {}",
        "Etkin durumlar okunamadı: {}",
    ),
    (
        "tui_nothing_to_optimize",
        "Nothing to optimize.",
        "Optimize edilecek bir şey yok.",
    ),
    (
        "tui_report_copied",
        "Report written to {} and copied to the clipboard",
        "Rapor {} konumuna yazıldı ve panoya kopyalandı",
    ),
    (
        "tui_report_failed",
        "Could not write {}: {} (report copied to the clipboard)",
        "{} yazılamadı: {} (rapor yine de panoya kopyalandı)",
    ),
    (
        "tui_report_no_dir",
        "Could not find a directory for the report (report copied to the clipboard)",
        "Rapor için dizin bulunamadı (rapor yine de panoya kopyalandı)",
    ),
    (
        "tui_profile_matches",
        "The profile already matches the system.",
        "Profil zaten sistemle uyumlu.",
    ),
    (
        "tui_backup_matches",
        "The system already matches this backup.",
        "Sistem zaten bu geri dönüş noktasıyla uyumlu.",
    ),
    (
        "tui_autostart_updated",
        "Autostart entry updated.",
        "Otomatik başlatma kaydı güncellendi.",
    ),
    (
        "tui_autostart_removed",
        "Autostart entry moved to trash: {}",
        "Otomatik başlatma kaydı çöp kutusuna taşındı: {}",
    ),
    (
        "tui_backup_deleted",
        "Backup moved to trash: {}",
        "Geri dönüş noktası çöp kutusuna taşındı: {}",
    ),
    ("tui_created", "Created {}", "Oluşturuldu: {}"),
    ("tui_saved_backup", "Saved {}", "Kaydedildi: {}"),
    (
        "restore_point_name",
        "Restore Point ({})",
        "Geri Dönüş Noktası ({})",
    ),
    (
        "tui_name_required",
        "A name is required.",
        "Bir isim gerekli.",
    ),
    (
        "tui_command_required",
        "A command is required.",
        "Bir komut gerekli.",
    ),
    ("tui_language_title", "Language", "Dil"),
    ("tui_language_set", "Language: {}", "Dil: {}"),
    (
        "tui_report_title",
        "BootFN Boot Analysis Report",
        "BootFN Açılış Analizi Raporu",
    ),
    (
        "tui_report_footer",
        "Generated by BootFN TUI",
        "BootFN TUI tarafından oluşturuldu",
    ),
    (
        "tui_bar_menu",
        "Enter: choose    Up/Down: move    Esc: cancel",
        "Enter: seç    Yukarı/Aşağı: gez    Esc: iptal",
    ),
    (
        "tui_bar_language",
        "Up/Down: choose    Enter: apply    Esc: cancel",
        "Yukarı/Aşağı: seç    Enter: uygula    Esc: iptal",
    ),
    (
        "tui_bar_confirm",
        "y: confirm    n or Esc: cancel",
        "y: onayla    n veya Esc: iptal",
    ),
    (
        "tui_bar_password",
        "Enter: run    Esc: cancel",
        "Enter: çalıştır    Esc: iptal",
    ),
    (
        "tui_bar_form",
        "Tab: next field    Enter: create    Esc: cancel",
        "Tab: sonraki alan    Enter: oluştur    Esc: iptal",
    ),
    (
        "tui_bar_profile_form",
        "Tab/arrows: move    space: cycle    Enter: create    Esc: cancel",
        "Tab/oklar: gez    boşluk: döngü    Enter: oluştur    Esc: iptal",
    ),
    (
        "tui_bar_delay",
        "digits or Up/Down: seconds    Enter: save    Esc: cancel",
        "rakam veya Yukarı/Aşağı: saniye    Enter: kaydet    Esc: iptal",
    ),
    (
        "tui_bar_info",
        "Up/Down or j/k: scroll    PageUp/PageDown: page    Esc/q: close",
        "Yukarı/Aşağı veya j/k: kaydır    PgUp/PgDn: sayfa    Esc/q: kapat",
    ),
    (
        "tui_bar_analysis",
        "o: optimize    w: report",
        "o: optimize et    w: rapor yaz",
    ),
    (
        "tui_bar_services",
        "Enter/a: actions   v: unit type   d/D: dependencies   l: journal  J/K: scroll",
        "Enter/a: işlemler   v: birim türü   d/D: bağımlılıklar   l: günlük  J/K: kaydır",
    ),
    (
        "tui_bar_autostart",
        "space: enable/disable    d: delay    n: add    x: remove  J/K: scroll",
        "boşluk: aç/kapat    d: gecikme    n: ekle    x: sil  J/K: kaydır",
    ),
    (
        "tui_bar_profiles",
        "Enter/a: apply    n: new    x: delete    b: restore point  J/K: scroll",
        "Enter/a: uygula    n: yeni    x: sil    b: geri dönüş noktası  J/K: kaydır",
    ),
    (
        "tui_bar_backups",
        "Enter/a or d: restore    x: delete    b: restore point  J/K: scroll",
        "Enter/a veya d: geri yükle    x: sil    b: geri dönüş noktası  J/K: kaydır",
    ),
    (
        "tui_bar_global",
        "q/Ctrl-C: quit    Tab: tab    ↑/↓: move    ?: help    L: language",
        "q/Ctrl-C: çık    Tab: sekme    ↑/↓: gez    ?: yardım    L: dil",
    ),
    ("tui_help_navigation", "Navigation", "Gezinme"),
    (
        "tui_help_quit",
        "  q / Ctrl-C        quit",
        "  q / Ctrl-C        çıkış",
    ),
    (
        "tui_help_tab",
        "  Tab / Shift+Tab  switch tab",
        "  Tab / Shift+Tab  sekme değiştir",
    ),
    (
        "tui_help_tab_keys",
        "  1 - 5            jump straight to a tab",
        "  1 - 5            doğrudan o sekmeye git",
    ),
    (
        "tui_help_move",
        "  Up / Down        move in a list, scroll one line",
        "  Yukarı / Aşağı   listede gez, bir satır kaydır",
    ),
    (
        "tui_help_page",
        "  PageUp/PageDown  scroll a page quickly",
        "  PgUp/PgDn        sayfayı hızlı kaydır",
    ),
    (
        "tui_help_language",
        "  L                choose the language",
        "  L                dili seç",
    ),
    (
        "tui_help_info",
        "  Info panes       j/k or Up/Down scroll, PgUp/PgDn page, g/G top/end, Esc/q close",
        "  Bilgi panelleri  j/k veya Yukarı/Aşağı kaydır, PgUp/PgDn sayfa, g/G baş/son, Esc/q kapat",
    ),
    (
        "tui_help_mouse",
        "  Mouse             click a tab or row, wheel scrolls lists and details",
        "  Fare              sekmeye/satıra tıkla, tekerlek listeleri ve detayları kaydırır",
    ),
    ("tui_help_services", "Services", "Servisler"),
    (
        "tui_help_view",
        "  v or Left/Right  unit type: services, others, devices",
        "  v veya Sol/Sağ    birim türü: servisler, diğerleri, aygıtlar",
    ),
    (
        "tui_help_search",
        "  /                search name and description (Up/Down: move)",
        "  /                ad ve açıklamada ara (Yukarı/Aşağı: gez)",
    ),
    (
        "tui_help_filters",
        "  f / t / s        cycle status / type / sort filters",
        "  f / t / s        durum / tür / sıralama filtresi",
    ),
    (
        "tui_help_actions",
        "  Enter or a       action menu (boot enable/disable, start/stop now, mask)",
        "  Enter veya a     işlem menüsü (açılışta etkinleştir/kapat, şimdi başlat/durdur, maskele)",
    ),
    (
        "tui_help_log",
        "  l                journal log for the selected unit",
        "  l                seçili birimin günlüğü",
    ),
    (
        "tui_help_deps",
        "  d / D            dependencies / reverse dependencies",
        "  d / D            bağımlılıklar / ters bağımlılıklar",
    ),
    (
        "tui_help_detail_scroll",
        "  J/K or PgUp/PgDn  scroll details (Services, Profiles, Autostart, Backups)",
        "  J/K veya PgUp/PgDn  detayları kaydır (Servisler, Profiller, Başlangıç, Geri Dönüş)",
    ),
    ("tui_help_analysis", "Analysis", "Analiz"),
    (
        "tui_help_optimize",
        "  o                disable every recommended service",
        "  o                önerilen tüm servisleri kapat",
    ),
    (
        "tui_help_report",
        "  w                write a text report",
        "  w                metin raporu yaz",
    ),
    ("tui_help_autostart", "Autostart", "Başlangıç"),
    (
        "tui_help_toggle",
        "  space            enable or disable the entry",
        "  boşluk           kaydı aç veya kapat",
    ),
    (
        "tui_help_delay",
        "  d                set the delay (Up/Down steps a second)",
        "  d                gecikmeyi gir (Yukarı/Aşağı birer saniye)",
    ),
    (
        "tui_help_add_remove",
        "  n / x            add a new entry / remove selected",
        "  n / x            yeni kayıt ekle / seçileni sil",
    ),
    ("tui_help_profiles", "Profiles", "Profiller"),
    (
        "tui_help_apply",
        "  Enter or a       apply the selected profile",
        "  Enter veya a     seçili profili uygula",
    ),
    (
        "tui_help_custom_new",
        "  n                create a custom profile",
        "  n                özel profil oluştur",
    ),
    (
        "tui_help_custom_delete",
        "  x                delete the selected custom profile",
        "  x                seçili özel profili sil",
    ),
    (
        "tui_help_profile_backup",
        "  b                create a restore point from the current state",
        "  b                mevcut durumdan geri dönüş noktası oluştur",
    ),
    ("tui_help_backups", "Backups", "Geri Dönüş"),
    (
        "tui_help_backup",
        "  b                create a restore point",
        "  b                geri dönüş noktası oluştur",
    ),
    (
        "tui_help_restore",
        "  Enter/a or d / x  restore / delete the selected backup",
        "  Enter/a veya d / x  seçili geri dönüş noktasını geri yükle / sil",
    ),
    (
        "tui_help_reload",
        "  r                reload system data",
        "  r                sistem verisini yenile",
    ),
    ("tui_name", "Name", "Ad"),
    ("tui_backup", "Backup", "Geri Dönüş Noktası"),
    ("tui_services", "Services", "Servisler"),
    ("tui_profile_label", "Profile: {}", "Profil: {}"),
    ("tui_saved", "Saved: {}", "Kaydedildi: {}"),
    (
        "tui_no_profile_selected",
        "No profile selected.",
        "Profil seçilmedi.",
    ),
    (
        "tui_no_entry_selected",
        "No entry selected.",
        "Kayıt seçilmedi.",
    ),
    (
        "tui_potential_savings",
        "Potential savings",
        "Potansiyel kazanç",
    ),
    (
        "tui_remove_autostart",
        "Remove autostart entry \"{}\"? Trash: {} — file: {}",
        "\"{}\" otomatik başlatma kaydı kaldırılsın mı? Çöp: {} — dosya: {}",
    ),
    (
        "tui_delete_backup_prompt",
        "Delete backup \"{}\"? Trash: {} — file: {}",
        "\"{}\" geri dönüş noktası silinsin mi? Çöp: {} — dosya: {}",
    ),
    (
        "tui_delete_profile_prompt",
        "Delete the custom profile \"{}\"? Trash: {} — file: {}",
        "\"{}\" özel profili silinsin mi? Çöp: {} — dosya: {}",
    ),
    (
        "tui_apply_profile_prompt",
        "Apply this profile? ({})",
        "Bu profil uygulansın mı? ({})",
    ),
    (
        "tui_restore_backup_prompt",
        "Restore this backup? ({})",
        "Bu geri dönüş noktasına dönülsün mü? ({})",
    ),
    ("tui_help_title", "Help", "Yardım"),
    ("tui_authentication", "Authentication", "Kimlik Doğrulama"),
    ("tui_sudo_password", "sudo password:", "sudo şifresi:"),
    (
        "tui_info_hint",
        "Esc/q: close, j/k: scroll, PgUp/PgDn: page, g/G: top/end",
        "Esc/q: kapat, j/k: kaydır, PgUp/PgDn: sayfa, g/G: baş/son",
    ),
    ("tui_title_log", "Log: {}", "Günlük: {}"),
    (
        "tui_title_dependencies",
        "Dependencies: {}",
        "Bağımlılıklar: {}",
    ),
    (
        "tui_title_reverse_dependencies",
        "Reverse dependencies: {}",
        "Ters bağımlılıklar: {}",
    ),
    ("err_run", "could not run {}: {}", "{} çalıştırılamadı: {}"),
    ("err_exit", "{} exited with an error", "{} hata verdi"),
    ("err_timeout", "{} timed out", "{} zaman aşımına uğradı"),
    ("err_cancelled", "{} was cancelled", "{} iptal edildi"),
    (
        "err_exit_detail",
        "{} exited with an error: {}",
        "{} hata verdi: {}",
    ),
    (
        "err_parse",
        "could not read the output of {}",
        "{} çıktısı okunamadı",
    ),
    ("err_read_path", "could not read {}: {}", "{} okunamadı: {}"),
    (
        "err_create_dir",
        "could not create {}: {}",
        "{} oluşturulamadı: {}",
    ),
    (
        "err_no_config_dir",
        "could not find the configuration directory",
        "yapılandırma dizini bulunamadı",
    ),
    (
        "err_write_path",
        "could not write {}: {}",
        "{} yazılamadı: {}",
    ),
    (
        "err_remove_path",
        "could not remove {}: {}",
        "{} silinemedi: {}",
    ),
    (
        "err_write_profile",
        "could not write the profile: {}",
        "profil yazılamadı: {}",
    ),
    (
        "err_encode_backup",
        "could not encode the backup: {}",
        "geri dönüş noktası kodlanamadı: {}",
    ),
    (
        "err_sudo",
        "could not run sudo: {}",
        "sudo çalıştırılamadı: {}",
    ),
    ("tahmini_saving", "Estimated Savings", "Tahmini Kazanç"),
    (
        "cups_service_desc",
        "Printer Service (CUPS)",
        "Yazıcı Servisi (CUPS)",
    ),
    ("bluetooth_desc", "Bluetooth Support", "Bluetooth Desteği"),
    (
        "docker_desc",
        "Docker Container Engine",
        "Docker Konteyner Motoru",
    ),
    (
        "postgresql_desc",
        "PostgreSQL Database",
        "PostgreSQL Veritabanı",
    ),
    ("ssh_desc", "SSH Remote Access", "SSH Uzaktan Erişim"),
    (
        "cups_browsed_desc",
        "Network Printer Discoverer",
        "Ağ Yazıcısı Bulucu",
    ),
    (
        "nm_wait_online_desc",
        "Wait for Network Online",
        "Ağ Bağlantısını Bekleme",
    ),
    (
        "mysql_desc",
        "MySQL / MariaDB Database",
        "MySQL / MariaDB Veritabanı",
    ),
    (
        "avahi_desc",
        "Local Network Discovery (Avahi)",
        "Yerel Ağ Keşfi (Avahi)",
    ),
    (
        "modem_desc",
        "Cellular Modem Controller",
        "Hücresel Modem Kontrolü",
    ),
    ("unknown", "Unknown", "Bilinmiyor"),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn table_has_both_languages_for_every_key() {
        assert!(!TRANSLATIONS.is_empty());
        for (key, en, tr) in TRANSLATIONS {
            assert!(!key.is_empty(), "empty key");
            assert!(!en.is_empty(), "missing English for {key}");
            assert!(!tr.is_empty(), "missing Turkish for {key}");
        }
    }

    #[test]
    fn duplicate_keys_are_rejected_by_the_map() {
        let mut seen = std::collections::HashSet::new();
        for (key, _, _) in TRANSLATIONS {
            assert!(seen.insert(*key), "duplicate key: {key}");
        }
    }

    #[test]
    fn translations_resolve_in_both_languages() {
        assert_eq!(translation(Lang::En, "tab_services"), "Services");
        assert_eq!(translation(Lang::Tr, "tab_services"), "Servisler");
        assert_eq!(translation(Lang::Tr, "tab_profiles"), "Profiller");
    }

    #[test]
    fn unknown_keys_are_returned_unchanged() {
        assert_eq!(translation(Lang::Tr, "does_not_exist"), "does_not_exist");
    }

    #[test]
    fn every_language_is_listed_once() {
        assert_eq!(Lang::ALL, [Lang::En, Lang::Tr]);
        assert_eq!(Lang::Tr.code(), "tr");
        assert_eq!(Lang::Tr.native_name(), "Türkçe");
    }

    #[test]
    fn fill_does_not_replace_placeholders_inside_a_value() {
        let text = fill(
            "{} failed: {} (completed: {})",
            &["enable", "foo {} bar", "none"],
        );
        assert_eq!(text, "enable failed: foo {} bar (completed: none)");
    }

    #[test]
    fn turkish_bulk_prompt_shows_the_plan_summary() {
        let prompt = fill(
            translation(Lang::Tr, "tui_prompt_bulk"),
            &["enable 0 · start 0 · disable 2 · stop 1"],
        );
        assert_eq!(
            prompt,
            "Önerilen servisler kapatılsın mı? (enable 0 · start 0 · disable 2 · stop 1)"
        );
    }

    fn turkish_lowercase(text: &str) -> String {
        let mut lower = String::with_capacity(text.len());
        for character in text.chars() {
            match character {
                'İ' => lower.push('i'),
                'I' => lower.push('ı'),
                other => lower.extend(other.to_lowercase()),
            }
        }
        lower
    }

    fn has_standalone_bas(text: &str) -> bool {
        text.split(|character: char| !character.is_alphabetic())
            .any(|word| turkish_lowercase(word) == "bas")
    }

    #[test]
    fn turkish_ui_uses_consistent_terms_and_basin() {
        for (key, _, tr) in TRANSLATIONS {
            let lower = turkish_lowercase(tr);
            assert!(!lower.contains("hizmet"), "{key}: {tr}");
            assert!(!lower.contains("yedek"), "{key}: {tr}");
            assert!(!lower.contains("geri yükleme"), "{key}: {tr}");
            assert!(!lower.contains("en iyile"), "{key}: {tr}");
            assert!(!has_standalone_bas(tr), "{key}: {tr} does not use basın");
        }
    }

    #[test]
    fn action_bars_fit_eighty_columns_in_both_languages() {
        for key in [
            "tui_bar_services",
            "tui_bar_profiles",
            "tui_bar_analysis",
            "tui_bar_autostart",
            "tui_bar_backups",
        ] {
            for lang in Lang::ALL {
                let text = translation(lang, key);
                assert!(
                    text.chars().count() <= 80,
                    "{key} ({lang:?}): {} chars: {text}",
                    text.chars().count()
                );
            }
        }
    }

    fn temp_config_dir(case: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("opencode-i18n-{case}"));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("create temp dir");
        dir
    }

    #[test]
    fn saved_language_falls_back_to_the_legacy_config() {
        let dir = temp_config_dir("legacy");
        let primary = dir.join("bootfn-tui/config.json");
        let legacy = dir.join("linux-boot-analyzer-tui/config.json");
        std::fs::create_dir_all(legacy.parent().expect("parent")).expect("create legacy dir");
        std::fs::write(&legacy, "{\"lang\": \"tr\"}\n").expect("write legacy");

        assert_eq!(
            saved_language_from([Some(primary.clone()), Some(legacy.clone())]),
            Some(Lang::Tr)
        );

        std::fs::create_dir_all(primary.parent().expect("parent")).expect("create primary dir");
        std::fs::write(&primary, "{\"lang\": \"en\"}\n").expect("write primary");
        assert_eq!(
            saved_language_from([Some(primary.clone()), Some(legacy.clone())]),
            Some(Lang::En)
        );

        std::fs::write(&primary, "{ broken").expect("write broken");
        assert_eq!(
            saved_language_from([Some(primary.clone()), Some(legacy.clone())]),
            Some(Lang::Tr)
        );

        std::fs::write(&primary, "{\"other\": true}\n").expect("write without lang");
        assert_eq!(
            saved_language_from([Some(primary), Some(legacy)]),
            Some(Lang::Tr)
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn save_language_to_writes_the_primary_config_atomically() {
        let dir = temp_config_dir("save");
        let path = dir.join("nested/config.json");

        save_language_to(&path, Lang::Tr);

        assert_eq!(
            fs::read_to_string(&path).expect("read"),
            "{\n  \"lang\": \"tr\"\n}\n"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn empty_locale_variables_fall_back_to_the_next_one() {
        assert_eq!(
            detect_language_from(
                Some(String::new()),
                Some(String::new()),
                Some("tr_TR.UTF-8".to_string())
            ),
            Lang::Tr
        );
        assert_eq!(
            detect_language_from(
                Some("en_US.UTF-8".to_string()),
                Some("tr_TR.UTF-8".to_string()),
                Some("tr_TR.UTF-8".to_string())
            ),
            Lang::En
        );
        assert_eq!(
            detect_language_from(None, Some("tr_TR.UTF-8".to_string()), None),
            Lang::Tr
        );
        assert_eq!(detect_language_from(None, None, None), Lang::En);
    }

    #[test]
    fn known_keys_can_be_checked() {
        assert!(has("tab_services"));
        assert!(!has("does_not_exist"));
    }

    #[test]
    fn detects_language_from_a_locale_name() {
        assert_eq!(Lang::from_code("tr_TR.UTF-8"), None);
        assert_eq!(Lang::from_code("tr"), Some(Lang::Tr));
        assert_eq!(Lang::from_code("EN"), Some(Lang::En));
        assert_eq!(Lang::from_code("de"), None);
    }
}
