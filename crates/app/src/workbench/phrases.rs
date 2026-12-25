//! 自定义短语交换在预览阶段读取独立副本，确认后交给资源事务写入。

use std::{
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    path::Path,
};

use rime_gui_core::{
    config_store::Change,
    phrase_exchange::{ColumnMapping, Preview, ThirdColumn, parse},
};

pub(super) const FILENAME: &str = "custom_phrase.txt";
const MAX_BYTES: usize = 8 * 1024 * 1024;

#[derive(Default)]
pub(super) struct Dialog {
    preview: Option<Preview>,
    before: Option<Vec<u8>>,
    pub status: String,
}

pub(super) fn mapping(text: i32, code: i32, third: i32) -> Result<ColumnMapping, String> {
    let text = usize::try_from(text).map_err(|_| "请选择词条列")?;
    let code = usize::try_from(code).map_err(|_| "请选择编码列")?;
    let third = match third {
        0 => None,
        1 => Some((2, ThirdColumn::Order)),
        2 => Some((2, ThirdColumn::Weight)),
        _ => return Err("请选择第三列的含义".into()),
    };
    Ok(ColumnMapping { text, code, third })
}

fn read_file(path: &Path) -> Result<Vec<u8>, String> {
    if !path.is_absolute() {
        return Err("请填写文件的完整路径".into());
    }
    let metadata = fs::symlink_metadata(path).map_err(|_| "无法读取短语文件")?;
    if !metadata.is_file() || metadata.file_type().is_symlink() {
        return Err("请选择普通短语文本文件".into());
    }
    let mut bytes = Vec::new();
    File::open(path)
        .map_err(|_| "无法打开短语文件")?
        .take(MAX_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| "短语文件读取中断")?;
    if bytes.len() > MAX_BYTES {
        return Err("短语文件超过 8 MiB 限制".into());
    }
    Ok(bytes)
}

impl Dialog {
    pub fn clear(&mut self) {
        self.preview = None;
        self.before = None;
        self.status.clear();
    }

    pub fn preview_import(
        &mut self,
        path: &Path,
        target: &Path,
        mapping: ColumnMapping,
    ) -> Result<(), String> {
        self.clear();
        let bytes = read_file(path)?;
        self.prepare(&bytes, target, mapping)
    }

    pub fn preview_saved(&mut self, target: &Path, mapping: ColumnMapping) -> Result<(), String> {
        self.clear();
        let bytes = read_file(&target.join(FILENAME))?;
        self.prepare(&bytes, target, mapping)
    }

    #[cfg(test)]
    fn preview_text(
        &mut self,
        text: &str,
        target: &Path,
        mapping: ColumnMapping,
    ) -> Result<(), String> {
        self.clear();
        self.prepare(text.as_bytes(), target, mapping)
    }

    fn prepare(
        &mut self,
        bytes: &[u8],
        target: &Path,
        mapping: ColumnMapping,
    ) -> Result<(), String> {
        if !target.is_absolute() || !target.is_dir() {
            return Err("当前短语管理目录不可用".into());
        }
        let path = target.join(FILENAME);
        let before = match fs::symlink_metadata(&path) {
            Ok(_) => Some(read_file(&path)?),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
            Err(_) => return Err("无法核对原短语文件".into()),
        };
        let preview = parse(bytes, mapping).map_err(|error| error.to_string())?;
        self.status = format!(
            "{} 条有效短语，{} 行需要处理；确认后更新 {}",
            preview.rows().len(),
            preview.issues().len(),
            FILENAME
        );
        self.before = before;
        self.preview = Some(preview);
        Ok(())
    }

    pub fn rows(&self) -> Vec<String> {
        self.preview.as_ref().map_or_else(Vec::new, |preview| {
            preview
                .rows()
                .iter()
                .take(200)
                .map(|row| {
                    format!(
                        "第 {} 行  {}  ·  {}{}",
                        row.line,
                        row.phrase.code,
                        row.phrase.text,
                        row.phrase
                            .third
                            .as_ref()
                            .map_or_else(String::new, |value| format!("  ·  {value}"))
                    )
                })
                .collect()
        })
    }

    pub fn issues(&self) -> String {
        self.preview.as_ref().map_or_else(String::new, |preview| {
            preview
                .issues()
                .iter()
                .take(100)
                .map(|issue| format!("第 {} 行  {}", issue.line, issue.reason))
                .collect::<Vec<_>>()
                .join("\n")
        })
    }

    pub fn can_apply(&self) -> bool {
        self.preview.as_ref().is_some_and(Preview::can_apply)
    }

    pub fn planned_change(&self) -> Result<Change, String> {
        let preview = self.preview.as_ref().ok_or("请先预览短语文件")?;
        Ok(Change {
            file: FILENAME.into(),
            before: self.before.clone(),
            after: Some(preview.export().map_err(|error| error.to_string())?),
        })
    }

    /// 排他创建导出目标，写入失败移除本次产生的文件。
    pub fn export_file(&self, path: &Path) -> Result<(), String> {
        if !path.is_absolute() {
            return Err("请填写导出文件的完整路径".into());
        }
        let bytes = self.planned_change()?.after.ok_or("短语内容不可用")?;
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(path)
            .map_err(|_| "无法创建导出文件，请使用尚不存在的文件名")?;
        if file
            .write_all(&bytes)
            .and_then(|_| file.sync_all())
            .is_err()
        {
            drop(file);
            let _ = fs::remove_file(path);
            return Err("短语导出失败，请核对可用空间".into());
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preview_keeps_source_and_target_and_retains_exact_baseline() {
        let temp = tempfile::tempdir().unwrap();
        let source = temp.path().join("import.tsv");
        let target = temp.path().join("target");
        fs::create_dir(&target).unwrap();
        let original = "# 原文件\n旧词\told\t1\n";
        let imported = "\u{feff}# 中文\r\n您好\\n\tnin hao\t002\t额外列\r\n";
        fs::write(target.join(FILENAME), original).unwrap();
        fs::write(&source, imported).unwrap();
        let mut dialog = Dialog::default();
        dialog
            .preview_import(&source, &target, mapping(0, 1, 1).unwrap())
            .unwrap();
        let change = dialog.planned_change().unwrap();
        assert_eq!(change.before.unwrap(), original.as_bytes());
        assert_eq!(change.after.unwrap(), imported.as_bytes());
        assert_eq!(fs::read(&source).unwrap(), imported.as_bytes());
        assert_eq!(
            fs::read(target.join(FILENAME)).unwrap(),
            original.as_bytes()
        );
        let output = temp.path().join("export.tsv");
        dialog.export_file(&output).unwrap();
        assert_eq!(fs::read(&output).unwrap(), imported.as_bytes());
        assert!(dialog.export_file(&output).is_err());
    }

    #[test]
    fn failed_repreview_invalidates_prior_confirmation_and_reports_lines() {
        let target = tempfile::tempdir().unwrap();
        let mut dialog = Dialog::default();
        let mapping = mapping(0, 1, 1).unwrap();
        dialog
            .preview_text("词\tci\t1\n", target.path(), mapping)
            .unwrap();
        assert!(dialog.can_apply());
        dialog
            .preview_text("词\tci\twrong\n", target.path(), mapping)
            .unwrap();
        assert!(!dialog.can_apply());
        assert!(dialog.issues().contains("第 1 行"));
        assert!(dialog.planned_change().is_err());
        assert!(
            dialog
                .preview_import(Path::new("relative.tsv"), target.path(), mapping)
                .is_err()
        );
        assert!(!dialog.can_apply());
    }

    #[test]
    fn saved_export_uses_current_file_and_weight_mapping_is_explicit() {
        let target = tempfile::tempdir().unwrap();
        let bytes = "ci\t词\t0.25\n";
        fs::write(target.path().join(FILENAME), bytes).unwrap();
        let mut dialog = Dialog::default();
        dialog
            .preview_saved(target.path(), mapping(1, 0, 2).unwrap())
            .unwrap();
        assert!(dialog.can_apply());
        assert_eq!(
            dialog.planned_change().unwrap().after.unwrap(),
            bytes.as_bytes()
        );
        dialog
            .preview_saved(target.path(), mapping(1, 0, 1).unwrap())
            .unwrap();
        assert!(!dialog.can_apply());
    }
}
