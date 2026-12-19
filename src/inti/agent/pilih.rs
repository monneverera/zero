//! /model: pilih profil atau model langsung dari daftar endpoint, dan ingat pilihan terakhir.

use super::*;
use crate::llm::{chat_only, list_models};
use tokio::task::JoinSet;

const SHOW_MAX: usize = 40;

impl Agent {
    /// Pilih profil endpoint, atau tambah profil endpoint baru.
    pub(super) async fn endpoint_command(&mut self, rest: &str) {
        let args: Vec<&str> = rest.split_whitespace().collect();
        if args.is_empty() {
            let mut text = String::from("endpoint profil:");
            for name in self.config.profiles.keys() {
                let mark = if name == &self.profile { "●" } else { " " };
                text.push_str(&format!("\n{mark} {name}"));
            }
            text.push_str("\npilih: /endpoint <profil> · tambah: /endpoint add <url>");
            self.notice(text);
            return;
        }
        match args.as_slice() {
            ["add", url] => {
                let Some(name) = Self::endpoint_name(url) else {
                    self.notice("URL endpoint tidak valid; gunakan /endpoint add <url>");
                    return;
                };
                self.add_endpoint(&name, url).await;
            }
            ["add", url, name] => self.add_endpoint(name, url).await,
            [profile] if self.config.profiles.contains_key(*profile) => {
                self.use_profile(profile);
                self.emit_status();
            }
            [profile] => self.notice(format!("profil '{profile}' tidak ada. Ketik /endpoint untuk daftar")),
            _ => {
                self.notice("cara pakai: /endpoint <profil> atau /endpoint add <url> [nama]");
            }
        }
    }

    fn endpoint_name(url: &str) -> Option<String> {
        let parsed = reqwest::Url::parse(url).ok()?;
        if !matches!(parsed.scheme(), "http" | "https") {
            return None;
        }
        let mut name = parsed.host_str()?.to_ascii_lowercase().replace('.', "-");
        if let Some(port) = parsed.port() {
            name.push('-');
            name.push_str(&port.to_string());
        }
        let name: String = name.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-').collect();
        (!name.is_empty()).then_some(name)
    }

    async fn add_endpoint(&mut self, profile: &str, url: &str) {
        let url = url.trim().trim_end_matches('/');
        if url.is_empty() || (!url.starts_with("http://") && !url.starts_with("https://")) {
            self.notice("endpoint harus berupa URL http:// atau https://");
            return;
        }
        if !url.contains("://") || url.chars().any(char::is_whitespace) {
            self.notice("format endpoint tidak valid");
            return;
        }

        let mut disk = match crate::config::Config::load_global() {
            Ok(config) => config,
            Err(e) => {
                self.notice(format!("gagal membaca config global: {e}"));
                return;
            }
        };
        if disk.profiles.contains_key(profile) || self.config.profiles.contains_key(profile) {
            self.notice(format!("profil '{profile}' sudah ada; tidak ada yang ditimpa"));
            return;
        }
        let Some(mut profile_cfg) = self.config.profiles.get(&self.profile).cloned() else {
            self.notice(format!("profil aktif '{}' tidak ada", self.profile));
            return;
        };

        let (reply, response) = oneshot::channel();
        if self.events.send(Event::SecretInput {
            prompt: format!("API key untuk {profile} (kosong = tanpa key, Esc = batal)"),
            reply,
        }).is_err() {
            self.notice("tidak bisa membuka input API key");
            return;
        }
        let key = match response.await {
            Ok(Some(key)) if !key.is_empty() => Some(key),
            Ok(Some(_)) => None,
            Ok(None) => {
                self.notice("perubahan endpoint dibatalkan");
                return;
            }
            Err(e) => {
                self.notice(format!("input API key gagal: {e}"));
                return;
            }
        };

        if let Some(key) = &key {
            if let Err(e) = secrets::set(&profile, key) {
                self.notice(format!("gagal menyimpan API key di credential store: {e}"));
                return;
            }
        }
        profile_cfg.base_url = url.to_string();
        disk.profiles.insert(profile.to_string(), profile_cfg.clone());
        if let Err(e) = disk.save() {
            self.notice(format!("gagal menyimpan endpoint: {e}"));
            return;
        }

        self.config.profiles.insert(profile.to_string(), profile_cfg);
        self.profile = profile.to_string();
        let credential_note = if key.is_some() { " · API key tersimpan aman" } else { " · tanpa API key" };
        if let Err(e) = crate::config::set_last_profile(&self.home, &profile) {
            self.notice(format!("endpoint {profile} ditambahkan, tapi gagal mengingat profil: {e}"));
        } else {
            self.notice(format!("endpoint {profile} ditambahkan: {url}{credential_note} · profil lama tidak ditimpa"));
        }
        if let Some(key) = key {
            self.known_secrets.push(key);
        }
        self.emit_status();
    }

    /// Ganti model profil di memori saja (config.toml tidak ditulis). `None` = kembali ke bawaan profil.
    pub(super) fn set_model(&mut self, profile: &str, model: Option<&str>) {
        let Some(p) = self.config.profiles.get_mut(profile) else { return };
        match model {
            Some(m) => {
                self.base_models.entry(profile.to_string()).or_insert_with(|| p.model.clone());
                p.model = m.to_string();
            }
            None => {
                if let Some(orig) = self.base_models.remove(profile) {
                    p.model = orig;
                }
            }
        }
    }

    /// Dipanggil saat start: pakai model terakhir yang dipilih untuk profil aktif.
    pub fn restore_last_model(&mut self) {
        let profile = self.profile.clone();
        if let Some(m) = crate::config::last_model(&self.home, &profile) {
            self.set_model(&profile, Some(&m));
        }
    }

    fn remember(&mut self, profile: &str, model: Option<&str>) -> String {
        match crate::config::set_last_choice(&self.home, profile, model) {
            Ok(()) => "diingat untuk sesi berikutnya".into(),
            Err(e) => format!("tapi gagal disimpan: {e}"),
        }
    }

    async fn fetch_all(&self) -> Vec<(String, Result<Vec<String>, String>)> {
        let mut set = JoinSet::new();
        for (name, profile) in self.config.profiles.clone() {
            set.spawn(async move {
                let r = list_models(&name, &profile).await;
                (name, r)
            });
        }
        let mut out = Vec::new();
        while let Some(Ok(item)) = set.join_next().await {
            out.push(item);
        }
        out.sort_by(|a, b| a.0.cmp(&b.0));
        out
    }

    pub(super) async fn model_command(&mut self, rest: &str) {
        let args: Vec<&str> = rest.split_whitespace().collect();
        match args.as_slice() {
            [] => self.list_models_notice().await,
            [one] => {
                if self.config.profiles.contains_key(*one) {
                    self.use_profile(one);
                } else if let Some(name) =
                    self.config.profiles.iter().find(|(n, p)| self.base_model_of(n, p) == *one).map(|(n, _)| n.clone())
                {
                    self.use_profile(&name);
                } else {
                    let profile = self.profile.clone();
                    self.use_model(&profile, one).await;
                }
            }
            [p, id] if self.config.profiles.contains_key(*p) => self.use_model(p, id).await,
            [p, ..] => self.notice(format!("profil '{p}' tidak ada. Ketik /model untuk daftar")),
        }
        self.emit_status();
    }

    fn base_model_of(&self, name: &str, p: &crate::config::Profile) -> String {
        self.base_models.get(name).cloned().unwrap_or_else(|| p.model.clone())
    }

    fn use_profile(&mut self, name: &str) {
        self.set_model(name, None);
        self.profile = name.to_string();
        let model = self.config.profiles[name].model.clone();
        let saved = self.remember(name, None);
        self.notice(format!("pakai {name} ({model}), {saved}"));
    }

    async fn use_model(&mut self, profile: &str, id: &str) {
        let profile_cfg = self.config.profiles[profile].clone();
        let note = match list_models(profile, &profile_cfg).await {
            Ok(list) if list.iter().any(|m| m == id) => String::new(),
            Ok(_) => format!("\nperingatan: '{id}' tidak ada di daftar endpoint {profile}; tetap dicoba"),
            Err(e) => format!("\ndaftar endpoint tidak bisa diperiksa ({e}); tetap dicoba"),
        };
        self.set_model(profile, Some(id));
        self.profile = profile.to_string();
        let saved = self.remember(profile, Some(id));
        self.notice(format!("pakai {profile} ({id}), {saved}{note}"));
    }

    async fn list_models_notice(&mut self) {
        let fetched = self.fetch_all().await;
        let mut text = String::from("model tersedia (ganti: /model <profil> atau /model <profil> <id model>):");
        for (name, result) in fetched {
            let mark = if name == self.profile { "●" } else { " " };
            let current = self.config.profiles[&name].model.clone();
            text.push_str(&format!("\n{mark} {name}  ({current})"));
            match result {
                Ok(all) => {
                    let ids = chat_only(&all);
                    let shown: Vec<&str> = ids.iter().take(SHOW_MAX).map(String::as_str).collect();
                    text.push_str(&format!("\n    endpoint: {}", shown.join(", ")));
                    if ids.len() > SHOW_MAX {
                        text.push_str(&format!(", +{} lagi (ketik /model {name} <id> atau filter di popup)", ids.len() - SHOW_MAX));
                    }
                }
                Err(e) => text.push_str(&format!("\n    daftar endpoint gagal: {e}")),
            }
        }
        self.notice(text);
    }
}
