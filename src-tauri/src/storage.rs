use crate::models::{AppSettings, ConversationMeta, ExecutionMode, Project, Transcript};
use serde::de::DeserializeOwned;
use serde::Serialize;
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};
use uuid::Uuid;

pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

pub fn resolve_default_data_dir() -> PathBuf {
    let hdd_home = Path::new("/mnt/hdd/home/mukti");
    if hdd_home.is_dir() && is_dir_writable(hdd_home) {
        return hdd_home.join(".local/share/rustgravity");
    }
    dirs::data_local_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("rustgravity")
}

fn is_dir_writable(dir: &Path) -> bool {
    fs::metadata(dir)
        .map(|m| !m.permissions().readonly())
        .unwrap_or(false)
}

fn validate_id(id: &str) -> Result<(), String> {
    if id.is_empty()
        || id.contains('/')
        || id.contains('\\')
        || id.contains("..")
        || id.contains('\0')
    {
        return Err(format!("Invalid identifier: {id}"));
    }
    Ok(())
}

pub fn normalize_canonical_path(raw: &str) -> String {
    if let Some(unc) = raw.strip_prefix(r"\\?\UNC\") {
        return format!(r"\\{unc}");
    }
    if let Some(stripped) = raw.strip_prefix(r"\\?\") {
        return stripped.to_string();
    }
    raw.to_string()
}

pub struct Storage {
    root: PathBuf,
    io_lock: Mutex<()>,
}

impl Storage {
    pub fn new(root: PathBuf) -> Result<Self, String> {
        fs::create_dir_all(root.join("transcripts"))
            .map_err(|e| format!("Failed to create storage directories at {}: {e}", root.display()))?;
        Ok(Self {
            root,
            io_lock: Mutex::new(()),
        })
    }

    pub fn root_dir(&self) -> &Path {
        &self.root
    }

    fn settings_path(&self) -> PathBuf {
        self.root.join("settings.json")
    }

    fn projects_path(&self) -> PathBuf {
        self.root.join("projects.json")
    }

    fn conversations_path(&self) -> PathBuf {
        self.root.join("conversations_index.json")
    }

    fn dismissed_agy_ids_path(&self) -> PathBuf {
        self.root.join("dismissed_agy_ids.json")
    }

    fn transcript_path(&self, local_id: &str) -> Result<PathBuf, String> {
        validate_id(local_id)?;
        Ok(self.root.join("transcripts").join(format!("{local_id}.json")))
    }

    fn read_json_or_recover<T: DeserializeOwned + Default>(&self, path: &Path) -> Result<T, String> {
        if !path.exists() {
            return Ok(T::default());
        }
        let bytes = fs::read(path)
            .map_err(|e| format!("Failed to read {}: {e}", path.display()))?;
        match serde_json::from_slice::<T>(&bytes) {
            Ok(val) => Ok(val),
            Err(_) => {
                let mut corrupt_name = path
                    .file_name()
                    .unwrap_or_default()
                    .to_os_string();
                corrupt_name.push(".corrupt");
                let backup_path = path.with_file_name(corrupt_name);
                let _ = fs::rename(path, backup_path);
                Ok(T::default())
            }
        }
    }

    fn write_json_atomic<T: Serialize>(&self, path: &Path, value: &T) -> Result<(), String> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("Failed creating parent dir {}: {e}", parent.display()))?;
        }
        let payload = serde_json::to_vec_pretty(value)
            .map_err(|e| format!("Failed serializing JSON for {}: {e}", path.display()))?;
        let tmp_name = format!(
            ".{}.tmp.{}",
            path.file_name().unwrap_or_default().to_string_lossy(),
            Uuid::new_v4()
        );
        let tmp_path = path.with_file_name(tmp_name);
        {
            let mut file = File::create(&tmp_path)
                .map_err(|e| format!("Failed creating temp file {}: {e}", tmp_path.display()))?;
            file.write_all(&payload)
                .map_err(|e| format!("Failed writing temp file {}: {e}", tmp_path.display()))?;
            file.sync_all()
                .map_err(|e| format!("Failed syncing temp file {}: {e}", tmp_path.display()))?;
        }
        fs::rename(&tmp_path, path).map_err(|e| {
            let _ = fs::remove_file(&tmp_path);
            format!("Failed atomic rename to {}: {e}", path.display())
        })
    }

    pub fn load_settings(&self) -> Result<AppSettings, String> {
        let _guard = self.io_lock.lock().map_err(|_| "Storage lock poisoned".to_string())?;
        let mut settings: AppSettings = self.read_json_or_recover(&self.settings_path())?;
        if settings.data_dir.trim().is_empty() {
            settings.data_dir = self.root.to_string_lossy().to_string();
        }
        Ok(settings)
    }

    pub fn save_settings(&self, s: &AppSettings) -> Result<(), String> {
        let _guard = self.io_lock.lock().map_err(|_| "Storage lock poisoned".to_string())?;
        self.write_json_atomic(&self.settings_path(), s)
    }

    pub fn list_projects(&self) -> Result<Vec<Project>, String> {
        let _guard = self.io_lock.lock().map_err(|_| "Storage lock poisoned".to_string())?;
        self.read_json_or_recover(&self.projects_path())
    }

    pub fn add_project(&self, path: &str) -> Result<Project, String> {
        let trimmed = path.trim();
        if trimmed.is_empty() {
            return Err("Project path cannot be empty".to_string());
        }
        let p = Path::new(trimmed);
        if !p.is_dir() {
            return Err(format!("Directory does not exist: {trimmed}"));
        }
        let raw_canonical = fs::canonicalize(p)
            .unwrap_or_else(|_| p.to_path_buf())
            .to_string_lossy()
            .to_string();
        let canonical = normalize_canonical_path(&raw_canonical);

        let _guard = self.io_lock.lock().map_err(|_| "Storage lock poisoned".to_string())?;
        let mut projects: Vec<Project> = self.read_json_or_recover(&self.projects_path())?;
        if let Some(existing) = projects.iter().find(|proj| proj.path == canonical) {
            return Ok(existing.clone());
        }

        let name = Path::new(&canonical)
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .filter(|n| !n.is_empty())
            .unwrap_or_else(|| canonical.clone());

        let created = Project {
            id: Uuid::new_v4().to_string(),
            name,
            path: canonical,
            created_at_ms: now_ms(),
        };
        projects.push(created.clone());
        self.write_json_atomic(&self.projects_path(), &projects)?;
        Ok(created)
    }

    pub fn remove_project(&self, project_id: &str) -> Result<(), String> {
        let _guard = self.io_lock.lock().map_err(|_| "Storage lock poisoned".to_string())?;
        let mut projects: Vec<Project> = self.read_json_or_recover(&self.projects_path())?;
        projects.retain(|p| p.id != project_id);
        self.write_json_atomic(&self.projects_path(), &projects)?;

        // Detach conversations belonging to removed project into Not In Project rather than losing history
        let mut convs: Vec<ConversationMeta> = self.read_json_or_recover(&self.conversations_path())?;
        let mut changed = false;
        for c in &mut convs {
            if c.project_id.as_deref() == Some(project_id) {
                c.project_id = None;
                changed = true;
            }
        }
        if changed {
            self.write_json_atomic(&self.conversations_path(), &convs)?;
        }
        Ok(())
    }

    pub fn list_conversations(&self) -> Result<Vec<ConversationMeta>, String> {
        let _guard = self.io_lock.lock().map_err(|_| "Storage lock poisoned".to_string())?;
        let mut convs: Vec<ConversationMeta> = self.read_json_or_recover(&self.conversations_path())?;
        convs.sort_by(|a, b| b.updated_at_ms.cmp(&a.updated_at_ms));
        Ok(convs)
    }

    pub fn get_conversation(&self, local_id: &str) -> Result<Option<ConversationMeta>, String> {
        let _guard = self.io_lock.lock().map_err(|_| "Storage lock poisoned".to_string())?;
        let convs: Vec<ConversationMeta> = self.read_json_or_recover(&self.conversations_path())?;
        Ok(convs.into_iter().find(|c| c.local_id == local_id))
    }

    pub fn create_conversation(
        &self,
        project_id: Option<String>,
        title: &str,
        model: &str,
        effort: &str,
        mode: ExecutionMode,
    ) -> Result<ConversationMeta, String> {
        let _guard = self.io_lock.lock().map_err(|_| "Storage lock poisoned".to_string())?;
        let mut convs: Vec<ConversationMeta> = self.read_json_or_recover(&self.conversations_path())?;
        let ts = now_ms();
        let clean_title = if title.trim().is_empty() {
            "New Conversation"
        } else {
            title.trim()
        };
        let meta = ConversationMeta {
            local_id: Uuid::new_v4().to_string(),
            agy_conversation_id: None,
            project_id,
            title: clean_title.to_string(),
            pinned: false,
            created_at_ms: ts,
            updated_at_ms: ts,
            model: model.to_string(),
            effort: effort.to_string(),
            mode,
            last_usage: None,
        };
        convs.push(meta.clone());
        self.write_json_atomic(&self.conversations_path(), &convs)?;

        let empty_transcript = Transcript {
            local_id: meta.local_id.clone(),
            turns: Vec::new(),
        };
        let t_path = self.transcript_path(&meta.local_id)?;
        self.write_json_atomic(&t_path, &empty_transcript)?;
        Ok(meta)
    }

    pub fn update_conversation(&self, meta: ConversationMeta) -> Result<ConversationMeta, String> {
        validate_id(&meta.local_id)?;
        let _guard = self.io_lock.lock().map_err(|_| "Storage lock poisoned".to_string())?;
        let mut convs: Vec<ConversationMeta> = self.read_json_or_recover(&self.conversations_path())?;
        if let Some(slot) = convs.iter_mut().find(|c| c.local_id == meta.local_id) {
            *slot = meta.clone();
        } else {
            return Err(format!("Conversation not found: {}", meta.local_id));
        }
        self.write_json_atomic(&self.conversations_path(), &convs)?;
        Ok(meta)
    }

    pub fn delete_conversation(&self, local_id: &str) -> Result<(), String> {
        let t_path = self.transcript_path(local_id)?;
        let _guard = self.io_lock.lock().map_err(|_| "Storage lock poisoned".to_string())?;
        let mut convs: Vec<ConversationMeta> = self.read_json_or_recover(&self.conversations_path())?;
        let removed_agy_id = convs
            .iter()
            .find(|c| c.local_id == local_id)
            .and_then(|c| c.agy_conversation_id.clone());
        convs.retain(|c| c.local_id != local_id);
        self.write_json_atomic(&self.conversations_path(), &convs)?;
        if let Some(agy_id) = removed_agy_id {
            let mut dismissed: Vec<String> =
                self.read_json_or_recover(&self.dismissed_agy_ids_path())?;
            if !dismissed.contains(&agy_id) {
                dismissed.push(agy_id);
                let _ = self.write_json_atomic(&self.dismissed_agy_ids_path(), &dismissed);
            }
        }
        if t_path.exists() {
            let _ = fs::remove_file(t_path);
        }
        Ok(())
    }

    pub fn merge_imported_state(
        &self,
        imported_projects: Vec<Project>,
        imported_convs: Vec<ConversationMeta>,
    ) -> Result<(), String> {
        let _guard = self.io_lock.lock().map_err(|_| "Storage lock poisoned".to_string())?;
        let dismissed: Vec<String> = self.read_json_or_recover(&self.dismissed_agy_ids_path())?;
        let mut projects: Vec<Project> = self.read_json_or_recover(&self.projects_path())?;
        let mut convs: Vec<ConversationMeta> =
            self.read_json_or_recover(&self.conversations_path())?;

        let mut project_id_remap = std::collections::HashMap::<String, String>::new();
        let mut projects_dirty = false;

        for ip in imported_projects {
            if let Some(existing) = projects
                .iter()
                .find(|p| p.id == ip.id || p.path == ip.path)
            {
                if existing.id != ip.id {
                    project_id_remap.insert(ip.id, existing.id.clone());
                }
            } else {
                projects.push(ip);
                projects_dirty = true;
            }
        }

        let mut convs_dirty = false;
        for mut ic in imported_convs {
            if let Some(ref agy_id) = ic.agy_conversation_id {
                if dismissed.contains(agy_id) {
                    continue;
                }
            }
            if let Some(ref pid) = ic.project_id {
                if let Some(remapped) = project_id_remap.get(pid) {
                    ic.project_id = Some(remapped.clone());
                }
            }

            if let Some(existing) = convs.iter_mut().find(|c| {
                c.local_id == ic.local_id
                    || (c.agy_conversation_id.is_some()
                        && c.agy_conversation_id == ic.agy_conversation_id)
            }) {
                if ic.updated_at_ms > existing.updated_at_ms {
                    existing.updated_at_ms = ic.updated_at_ms;
                    convs_dirty = true;
                }
                if existing.project_id.is_none() && ic.project_id.is_some() {
                    existing.project_id = ic.project_id;
                    convs_dirty = true;
                }
                if (existing.title == "New Conversation" || existing.title.trim().is_empty())
                    && !ic.title.trim().is_empty()
                {
                    existing.title = ic.title;
                    convs_dirty = true;
                }
            } else {
                convs.push(ic);
                convs_dirty = true;
            }
        }

        if projects_dirty {
            self.write_json_atomic(&self.projects_path(), &projects)?;
        }
        if convs_dirty {
            self.write_json_atomic(&self.conversations_path(), &convs)?;
        }
        Ok(())
    }

    pub fn load_transcript(&self, local_id: &str) -> Result<Transcript, String> {
        let t_path = self.transcript_path(local_id)?;
        let _guard = self.io_lock.lock().map_err(|_| "Storage lock poisoned".to_string())?;
        if !t_path.exists() {
            return Ok(Transcript {
                local_id: local_id.to_string(),
                turns: Vec::new(),
            });
        }
        let bytes = fs::read(&t_path)
            .map_err(|e| format!("Failed reading transcript {}: {e}", t_path.display()))?;
        match serde_json::from_slice::<Transcript>(&bytes) {
            Ok(t) => Ok(t),
            Err(_) => {
                let backup = t_path.with_extension("json.corrupt");
                let _ = fs::rename(&t_path, backup);
                Ok(Transcript {
                    local_id: local_id.to_string(),
                    turns: Vec::new(),
                })
            }
        }
    }

    pub fn save_transcript(&self, t: &Transcript) -> Result<(), String> {
        let t_path = self.transcript_path(&t.local_id)?;
        let _guard = self.io_lock.lock().map_err(|_| "Storage lock poisoned".to_string())?;
        self.write_json_atomic(&t_path, t)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{ExecutionMode, StepKind, StepRecord, StepStatus, TurnRecord};
    use tempfile::tempdir;

    #[test]
    fn test_projects_and_conversations_roundtrip_and_dedup_path() {
        let dir = tempdir().unwrap();
        let store = Storage::new(dir.path().to_path_buf()).unwrap();
        let proj_dir = dir.path().join("demo-proj");
        std::fs::create_dir_all(&proj_dir).unwrap();

        let p1 = store.add_project(proj_dir.to_str().unwrap()).unwrap();
        let p2 = store.add_project(proj_dir.to_str().unwrap()).unwrap();
        assert_eq!(p1.id, p2.id);
        assert_eq!(p1.name, "demo-proj");

        let mut conv = store
            .create_conversation(
                Some(p1.id.clone()),
                "First chat",
                "gemini-4-carbon-high",
                "high",
                ExecutionMode::RequestReview,
            )
            .unwrap();
        assert_eq!(store.list_conversations().unwrap().len(), 1);

        conv.pinned = true;
        store.update_conversation(conv.clone()).unwrap();
        assert!(store.get_conversation(&conv.local_id).unwrap().unwrap().pinned);

        let mut transcript = store.load_transcript(&conv.local_id).unwrap();
        transcript.turns.push(TurnRecord {
            turn_id: "t1".into(),
            user_text: "Hello".into(),
            created_at_ms: 1,
            steps: vec![StepRecord {
                step_index: 1,
                kind: StepKind::AgentResponse,
                status: StepStatus::Done,
                text: "World".into(),
                tool_name: None,
                tool_params_json: None,
                tool_output: None,
                error_message: None,
                duration_seconds: Some(0.5),
            }],
            usage: None,
            denied_actions: vec![],
        });
        store.save_transcript(&transcript).unwrap();
        assert_eq!(store.load_transcript(&conv.local_id).unwrap().turns.len(), 1);

        store.delete_conversation(&conv.local_id).unwrap();
        assert!(store.list_conversations().unwrap().is_empty());
    }

    #[test]
    fn test_corrupt_json_recovers_with_backup() {
        let dir = tempdir().unwrap();
        let store = Storage::new(dir.path().to_path_buf()).unwrap();
        std::fs::write(dir.path().join("settings.json"), b"{not valid json").unwrap();

        let settings = store.load_settings().unwrap();
        assert_eq!(settings.default_mode, ExecutionMode::RequestReview);
        assert!(dir.path().join("settings.json.corrupt").exists());
    }

    #[test]
    fn test_rejects_path_traversal_in_transcript_id() {
        let dir = tempdir().unwrap();
        let store = Storage::new(dir.path().to_path_buf()).unwrap();
        assert!(store.load_transcript("../outside").is_err());
    }

    #[test]
    fn test_strip_windows_verbatim_prefix() {
        assert_eq!(
            normalize_canonical_path(r"\\?\C:\Users\mukti\Projects\MuktOS"),
            r"C:\Users\mukti\Projects\MuktOS"
        );
        assert_eq!(
            normalize_canonical_path(r"\\?\UNC\nas\share\repo"),
            r"\\nas\share\repo"
        );
        assert_eq!(
            normalize_canonical_path("/mnt/hdd/home/mukti"),
            "/mnt/hdd/home/mukti"
        );
    }
}
