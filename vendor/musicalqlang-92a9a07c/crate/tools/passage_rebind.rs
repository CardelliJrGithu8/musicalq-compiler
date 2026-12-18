use crate::{
    completion_session_store::{self as store, Session},
    passage_store::Selection,
};
use std::{
    fs::{File, OpenOptions},
    io::Write,
    path::Path,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    OldRead,
    OldAdmitted,
    NewRead,
    NewAdmitted,
}

pub struct Prepared {
    _old_bytes: Vec<u8>,
    _old: Session,
    _old_selection: Selection,
    new_bytes: Vec<u8>,
    _new: Session,
    selected: Selection,
}
fn prepare_with(args: &[String], mut hook: impl FnMut(Stage)) -> Result<Prepared, String> {
    if args.len() != 4 || args.iter().any(|a| a.starts_with('-')) {
        return Err("usage: completion-session rebind OLD_SESSION OLD_SELECTION NEW_SESSION NEW.audpassage; no options".into());
    }
    let old_bytes = store::read_bytes(Path::new(&args[0]), store::MAX_BYTES)?;
    hook(Stage::OldRead);
    let old_selection = Selection::load(Path::new(&args[1]))?;
    let old = old_selection.resolve(&old_bytes)?;
    hook(Stage::OldAdmitted);
    let new_bytes = store::read_bytes(Path::new(&args[2]), store::MAX_BYTES)?;
    hook(Stage::NewRead);
    let new = Session::parse(&new_bytes)?;
    hook(Stage::NewAdmitted);
    let (start, end) = old_selection.bounds();
    if end > new.config().frames {
        return Err("rebind range exceeds new session total".into());
    }
    if old.encode() != new.encode() {
        return Err("rebind requires complete canonical recipe equality".into());
    }
    let selected = Selection::capture(&new_bytes, start, end)?;
    Ok(Prepared {
        _old_bytes: old_bytes,
        _old: old,
        _old_selection: old_selection,
        new_bytes,
        _new: new,
        selected,
    })
}
impl Prepared {
    pub fn read(args: &[String]) -> Result<Self, String> {
        prepare_with(args, |_| {})
    }
    pub fn publish(&self, path: &Path, out: &mut impl Write) -> Result<(), String> {
        self.publish_with(path, out, |f, b| f.write_all(b), |f| f.sync_all())
    }
    fn publish_with(
        &self,
        path: &Path,
        out: &mut impl Write,
        writer: impl FnOnce(&mut File, &[u8]) -> std::io::Result<()>,
        sync: impl FnOnce(&File) -> std::io::Result<()>,
    ) -> Result<(), String> {
        if path.extension().and_then(|s| s.to_str()) != Some("audpassage")
            || path
                .file_name()
                .and_then(|s| s.to_str())
                .is_none_or(|s| s.contains(':'))
        {
            return Err(
                "rebind output requires .audpassage and UTF-8 filename without colon".into(),
            );
        }
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(path)
            .map_err(|e| format!("cannot claim rebind destination: {e}"))?;
        let bytes = self.selected.encode();
        let result = writer(&mut file, &bytes).and_then(|_| sync(&file));
        drop(file);
        result.map_err(|e| format!("rebind publication failed; destination retained: {e}"))?;
        let (start, end) = self.selected.bounds();
        let message = format!("rebound passage [{start},{end})\n");
        out.write_all(message.as_bytes())
            .and_then(|_| out.flush())
            .map_err(|e| format!("rebind selection published; success output failed: {e}"))?;
        Ok(())
    }
    #[cfg(test)]
    pub fn injected_publish(
        &self,
        path: &Path,
        out: &mut impl Write,
        writer: impl FnOnce(&mut File, &[u8]) -> std::io::Result<()>,
        sync: impl FnOnce(&File) -> std::io::Result<()>,
    ) -> Result<(), String> {
        self.publish_with(path, out, writer, sync)
    }
    #[cfg(test)]
    pub fn retained_bytes(&self) -> &[u8] {
        &self.new_bytes
    }
}
pub fn execute(args: &[String], out: &mut impl Write) -> Result<(), String> {
    let value = Prepared::read(args)?;
    value.publish(Path::new(&args[3]), out)
}
#[cfg(test)]
pub fn injected_prepare(args: &[String], hook: impl FnMut(Stage)) -> Result<Prepared, String> {
    prepare_with(args, hook)
}
