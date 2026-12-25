//! 只在显式启用的样本工作区操作学习库。

use std::{
    cell::RefCell,
    fs,
    io::{Read, Write},
    path::Path,
    rc::Rc,
};

use rime_gui_core::user_dictionary::{self, Backend, Preview, squirrel::IsolatedSquirrel};
use slint::ComponentHandle;

use super::{Sample, Workbench, WorkbenchWindow, refresh_and_schedule, start_job};

const DICTIONARY: &str = "synthetic";
const LIMIT: u64 = 16 * 1024 * 1024;

#[derive(Default)]
pub(super) struct Learning {
    backend: Option<IsolatedSquirrel>,
    pending: Option<Pending>,
}

enum Pending {
    Text(Preview),
    Snapshot(Vec<u8>),
}

pub(super) fn available() -> bool {
    cfg!(target_os = "macos") && std::env::var_os("RIME_GUI_TEST_DICT_MANAGER").is_some()
}

impl Learning {
    pub(super) fn clear_preview(&mut self) {
        self.pending = None;
    }

    fn backend(&mut self) -> Result<&mut IsolatedSquirrel, String> {
        if self.backend.is_none() {
            let executable = std::env::var_os("RIME_GUI_TEST_DICT_MANAGER")
                .filter(|_| cfg!(target_os = "macos"))
                .ok_or("当前目标没有已验证的隔离词典工具")?;
            let mut backend =
                IsolatedSquirrel::new(executable).map_err(|error| error.to_string())?;
            backend
                .create_dictionary(DICTIONARY)
                .map_err(|error| error.to_string())?;
            self.backend = Some(backend);
        }
        self.backend
            .as_mut()
            .ok_or_else(|| "隔离词典暂不可用".into())
    }

    fn preview(&mut self, path: &Path, snapshot: bool) -> Result<String, String> {
        self.clear_preview();
        if !path.is_absolute()
            || !fs::symlink_metadata(path).is_ok_and(|meta| meta.is_file() && !meta.is_symlink())
        {
            return Err("请选择普通学习词库文件的完整路径".into());
        }
        let mut bytes = Vec::new();
        fs::File::open(path)
            .and_then(|file| file.take(LIMIT + 1).read_to_end(&mut bytes))
            .map_err(|_| "无法读取学习词库文件")?;
        if bytes.len() as u64 > LIMIT {
            return Err("学习词库文件超过 16 MiB 限制".into());
        }
        if snapshot {
            let mut session = self
                .backend()?
                .open(DICTIONARY)
                .map_err(|error| error.to_string())?;
            let name = session
                .snapshot_dictionary(&bytes)
                .map_err(|error| error.to_string())?;
            if name != DICTIONARY {
                return Err(format!("此快照属于 {name}，当前隔离词典为 {DICTIONARY}"));
            }
            drop(session);
            self.pending = Some(Pending::Snapshot(bytes));
            return Ok("快照身份及读取已核对。确认后先备份当前词典，再合并。".into());
        }
        let preview = user_dictionary::parse_tsv(&bytes).map_err(|error| error.to_string())?;
        if !preview.issues().is_empty() {
            return Ok(preview
                .issues()
                .iter()
                .take(30)
                .map(|issue| format!("第 {} 行 · {}", issue.line, issue.reason))
                .collect::<Vec<_>>()
                .join("\n"));
        }
        if !preview.can_import() {
            return Ok("文件没有可导入的学习记录。".into());
        }
        let mut summary = format!(
            "可导入 {} 条学习记录 · 第三列为提交次数",
            preview.entries().len()
        );
        for entry in preview.entries().iter().take(20) {
            summary.push_str(&format!(
                "\n{} · {} · {}",
                entry.text, entry.code, entry.commits
            ));
        }
        self.pending = Some(Pending::Text(preview));
        Ok(summary)
    }

    fn apply(&mut self) -> Result<String, String> {
        let preview = self.pending.take().ok_or("请先预览学习词库")?;
        let backend = self.backend()?;
        match preview {
            Pending::Text(preview) => {
                let outcome = user_dictionary::import_text(backend, DICTIONARY, &preview)
                    .map_err(|error| error.to_string())?;
                Ok(format!(
                    "已导入 {} 条，隔离目录内已保留操作前备份。",
                    outcome.imported
                ))
            }
            Pending::Snapshot(bytes) => {
                user_dictionary::merge_snapshot(backend, DICTIONARY, &bytes)
                    .map_err(|error| error.to_string())?;
                let current = user_dictionary::export_text(backend, DICTIONARY)
                    .map_err(|error| error.to_string())?;
                Ok(format!(
                    "合并已完成，目前 {} 条学习记录。操作前已备份。",
                    current.entries().len()
                ))
            }
        }
    }

    fn export(&mut self, path: &Path, snapshot: bool) -> Result<String, String> {
        if !path.is_absolute() || path.exists() {
            return Err("请使用尚不存在的完整导出路径".into());
        }
        let backend = self.backend()?;
        let bytes = if snapshot {
            user_dictionary::backup(backend, DICTIONARY).map_err(|error| error.to_string())?
        } else {
            user_dictionary::export_text(backend, DICTIONARY)
                .and_then(|preview| preview.text())
                .map_err(|error| error.to_string())?
        };
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(path)
            .map_err(|_| "无法创建学习词库导出文件")?;
        if file
            .write_all(&bytes)
            .and_then(|()| file.sync_all())
            .is_err()
        {
            drop(file);
            let _ = fs::remove_file(path);
            return Err("学习词库写入失败，请核对目录及可用空间".into());
        }
        Ok(if snapshot {
            "已保存可读的学习词库快照"
        } else {
            "已导出学习词库 TSV"
        }
        .into())
    }
}

pub(super) fn render(window: &WorkbenchWindow, state: &Workbench) {
    window.set_learning_can_apply(
        state
            .sample
            .as_ref()
            .is_some_and(|sample| sample.learning.pending.is_some())
            && !state.busy,
    );
    window.set_learning_can_write(state.sample.is_some() && available() && !state.busy);
}

pub(super) fn bind(window: &WorkbenchWindow, shared: Rc<RefCell<Workbench>>) {
    fn run(job: &mut Workbench, operation: impl FnOnce(&mut Sample) -> Result<String, String>) {
        let Some(sample) = job.sample.as_mut() else {
            return;
        };
        job.status = match operation(sample) {
            Ok(message) | Err(message) => message,
        };
    }
    {
        let weak = window.as_weak();
        let shared = shared.clone();
        window.on_learning_preview(move |path, snapshot| {
            start_job(&weak, &shared, false, move |job| {
                run(job, |sample| {
                    sample.learning.preview(Path::new(path.as_str()), snapshot)
                });
            });
        });
    }
    {
        let weak = window.as_weak();
        let shared = shared.clone();
        window.on_learning_apply(move || {
            start_job(&weak, &shared, false, |job| {
                run(job, |sample| sample.learning.apply())
            });
        });
    }
    {
        let weak = window.as_weak();
        let shared = shared.clone();
        window.on_learning_export(move |path, snapshot| {
            start_job(&weak, &shared, false, move |job| {
                run(job, |sample| {
                    super::resources::check_export_location(
                        Path::new(path.as_str()),
                        Some(sample.store.root()),
                    )?;
                    sample.learning.export(Path::new(path.as_str()), snapshot)
                });
            });
        });
    }
    {
        let weak = window.as_weak();
        window.on_learning_clear(move || {
            if let Some(sample) = shared.borrow_mut().sample.as_mut() {
                sample.learning.clear_preview();
            }
            refresh_and_schedule(&weak, &shared);
        });
    }
}
