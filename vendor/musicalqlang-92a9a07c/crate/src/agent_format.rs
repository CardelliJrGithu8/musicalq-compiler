use crate::{source_map::SourceMap, syntax, table_resource::sha256, Span};
use std::{ffi::OsString, fs::File, io::Read, path::Path, thread};

const SOURCE_LIMIT: usize = 1_000_000;
const WIRE_LIMIT: usize = 512 * 1024;

pub struct FormatOutput {
    pub json: String,
    pub exit_code: i32,
}

fn quoted(value: &str) -> String {
    let mut out = String::from("\"");
    for character in value.chars() {
        match character {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\u{0}'..='\u{1f}' => out.push_str(&format!("\\u{:04x}", character as u32)),
            _ => out.push(character),
        }
    }
    out.push('"');
    out
}

fn object(fields: Vec<(&str, String)>) -> String {
    crate::agent_check::object(fields)
}

fn tokens<'a>(source: &'a str, spans: &[Span]) -> Vec<&'a str> {
    spans.iter().map(|span| &source[span.start..span.end]).collect()
}

fn comments(gap: &str) -> Vec<&str> {
    gap.split('\n').filter_map(|line| line.find("//").map(|at| &line[at..])).collect()
}

fn all_comments<'a>(source: &'a str, spans: &[Span]) -> Vec<&'a str> {
    let mut found = Vec::new();
    let mut last = 0;
    for span in spans {
        found.extend(comments(&source[last..span.start]));
        last = span.end;
    }
    found.extend(comments(&source[last..]));
    found
}

fn newline(out: &mut String) {
    if !out.is_empty() && !out.ends_with('\n') { out.push('\n'); }
}

fn indent(out: &mut String, level: usize) {
    if out.is_empty() || out.ends_with('\n') { out.push_str(&"    ".repeat(level)); }
}

#[derive(Debug)]
enum FormatFailure {
    Source(String),
    OutputLimit(String),
    Internal(String),
}

fn body(source: &str) -> Result<String, FormatFailure> {
    syntax::parse_module(source).map_err(|error| FormatFailure::Source(error.message))?;
    let spans = syntax::formatting_tokens(source).map_err(|error| FormatFailure::Source(error.message))?;
    let mut out = String::new();
    let mut level = 0usize;
    let mut last = 0;
    let mut previous = "";
    for span in &spans {
        for comment in comments(&source[last..span.start]) {
            newline(&mut out); indent(&mut out, level); out.push_str(comment); out.push('\n');
        }
        let token = &source[span.start..span.end];
        if token == "}" {
            newline(&mut out);
            level = level.checked_sub(1).ok_or_else(|| FormatFailure::Internal("formatter brace underflow".into()))?;
        }
        indent(&mut out, level);
        let identifier = previous.as_bytes().first().is_some_and(|b| b.is_ascii_alphabetic() || *b == b'_');
        let attached = matches!(token, ")" | "]" | "," | ":" | ";" | ".")
            || matches!(previous, "(" | "[" | ".")
            || (matches!(token, "(" | "[") && (identifier || matches!(previous, ")" | "]")));
        if !attached && !out.is_empty() && !out.ends_with('\n') && !out.ends_with(' ') { out.push(' '); }
        out.push_str(token);
        if token == "{" { level += 1; newline(&mut out); }
        if matches!(token, "}" | ";") { newline(&mut out); }
        last = span.end;
        previous = token;
        if out.len() > 16 * 1024 * 1024 { return Err(FormatFailure::OutputLimit("formatted representation exceeds bounded workspace".into())); }
    }
    for comment in comments(&source[last..]) {
        newline(&mut out); indent(&mut out, level); out.push_str(comment); out.push('\n');
    }
    if out.is_empty() { out.push('\n'); } else { newline(&mut out); }
    if out.len() > SOURCE_LIMIT { return Err(FormatFailure::OutputLimit("formatted source exceeds lexer1MB bound".into())); }
    let after = syntax::formatting_tokens(&out).map_err(|error| FormatFailure::Internal(error.message))?;
    if tokens(source, &spans) != tokens(&out, &after) || all_comments(source, &spans) != all_comments(&out, &after) {
        return Err(FormatFailure::Internal("formatter token/comment preservation check failed".into()));
    }
    syntax::parse_module(&out).map_err(|error| FormatFailure::Internal(error.message))?;
    Ok(out)
}

fn canonical(raw: &[u8]) -> Result<String, FormatFailure> {
    let mut map = SourceMap::default();
    map.insert_raw("format.input", "format.input", raw);
    let normalized = map.normalize("format.input").map_err(|(_, message)| FormatFailure::Source(message))?;
    let formatted = thread::scope(|scope| {
        thread::Builder::new().name("musicalqlang-format".into()).stack_size(crate::COMPILE_STACK_BYTES)
            .spawn_scoped(scope, || -> Result<String, FormatFailure> {
                let formatted = body(&normalized)?;
                if body(&formatted)? != formatted { return Err(FormatFailure::Internal("formatter idempotence check failed".into())); }
                Ok(formatted)
            }).map_err(|error| FormatFailure::Internal(error.to_string()))?.join().unwrap_or_else(|panic| std::panic::resume_unwind(panic))
    })?;
    Ok(if raw.starts_with(&[0xef, 0xbb, 0xbf]) { format!("\u{feff}{formatted}") } else { formatted })
}

#[derive(Default)]
struct Report {
    mode: Option<&'static str>,
    source: Option<String>,
    changed: Option<bool>,
    hash: Option<String>,
    edits: String,
    error: Option<(&'static str, &'static str, String)>,
    syntax_checked: bool,
}

impl Report {
    fn fail(&mut self, category: &'static str, code: &'static str, message: impl Into<String>) {
        self.error = Some((category, code, message.into())); self.changed = None; self.hash = None; self.edits = "[]".into();
    }

    fn render(&self) -> String {
        let status = if self.error.is_some() { "error" } else if self.mode == Some("check") && self.changed == Some(true) { "needs_format" } else { "ok" };
        let diagnostics = self.error.as_ref().map(|(category, code, message)| format!("[{}]", object(vec![
            ("category", quoted(category)), ("code", quoted(code)), ("message", quoted(&message.chars().take(2048).collect::<String>())),
        ]))).unwrap_or_else(|| "[]".into());
        object(vec![
            ("schema", quoted("musicalqlang.format/1")), ("style_version", "1".into()),
            ("mode", self.mode.map(quoted).unwrap_or_else(|| "null".into())), ("status", quoted(status)),
            ("source", self.source.clone().unwrap_or_else(|| "null".into())),
            ("changed", self.changed.map(|value| value.to_string()).unwrap_or_else(|| "null".into())),
            ("formatted_sha256", self.hash.as_deref().map(quoted).unwrap_or_else(|| "null".into())),
            ("edits", if self.edits.is_empty() { "[]".into() } else { self.edits.clone() }),
            ("diagnostics", diagnostics), ("syntax_checked", self.syntax_checked.to_string()),
            ("semantics_checked", "false".into()), ("source_written", "false".into()), ("truncated", "false".into()),
        ])
    }

    fn run(&mut self, args: &[OsString]) {
        let result = self.prepare(args);
        if let Err((category, code, message)) = result { self.fail(category, code, message); }
    }

    fn prepare(&mut self, args: &[OsString]) -> Result<(), (&'static str, &'static str, String)> {
        let usage = |message: &str| ("usage", "USAGE", message.to_string());
        if args.len() > 128 { return Err(usage("argument count exceeds 128")); }
        let strings = args.iter().map(|arg| arg.to_str().ok_or_else(|| usage("arguments must be Unicode"))).collect::<Result<Vec<_>, _>>()?;
        if strings.iter().map(|arg| arg.len()).sum::<usize>() > 16384 { return Err(usage("arguments exceed16KiB")); }
        if strings.first() != Some(&"format") || strings.len() < 2 { return Err(usage("expected format and one source path")); }
        let path = strings[1];
        if path.chars().count() > 4096 { return Err(usage("source identity exceeds4096 Unicode scalars")); }
        let mut format = false; let mut index = 2;
        while index < strings.len() {
            match strings[index] {
                "--check" | "--preview" if self.mode.is_none() => self.mode = Some(if strings[index] == "--check" { "check" } else { "preview" }),
                "--check" | "--preview" => return Err(usage("exactly one mode is required")),
                "--format" if !format && strings.get(index + 1) == Some(&"json") => { format = true; index += 1; }
                _ => return Err(usage("unsupported or duplicate formatter option")),
            }
            index += 1;
        }
        if !format || self.mode.is_none() { return Err(usage("one mode and --format json are required")); }
        let mut raw = Vec::new();
        File::open(Path::new(path)).and_then(|file| file.take(SOURCE_LIMIT as u64 + 1).read_to_end(&mut raw))
            .map_err(|error| ("io", "IO", error.to_string()))?;
        if raw.len() > SOURCE_LIMIT { return Err(("source", "SOURCE_LIMIT", "source exceeds1MB bound".into())); }
        self.source = Some(object(vec![("path", quoted(path)), ("byte_length", raw.len().to_string()), ("sha256", quoted(&sha256(&raw)))]));
        let formatted = canonical(&raw).map_err(|error| match error {
            FormatFailure::Source(message) => ("source", "SOURCE", message),
            FormatFailure::OutputLimit(message) => ("output-limit", "OUTPUT_LIMIT", message),
            FormatFailure::Internal(message) => ("internal", "INTERNAL", message),
        })?;
        self.syntax_checked = true; self.changed = Some(raw != formatted.as_bytes()); self.hash = Some(sha256(formatted.as_bytes()));
        self.edits = if self.mode == Some("preview") && self.changed == Some(true) { format!("[{}]", object(vec![
            ("raw_bytes", object(vec![("start", "0".into()), ("end", raw.len().to_string())])), ("replacement", quoted(&formatted)),
        ])) } else { "[]".into() };
        Ok(())
    }
}

pub fn requested(args: &[OsString]) -> bool {
    args.first().is_some_and(|arg| arg == "format") && crate::agent_check::requested(args)
}

pub fn format(args: &[OsString]) -> FormatOutput {
    let mut report = Report::default(); report.run(args);
    let mut json = report.render();
    if json.len() + 1 > WIRE_LIMIT { report.fail("output-limit", "OUTPUT_LIMIT", "preview exceeds512KiB; no edit emitted"); json = report.render(); }
    let exit_code = if report.error.is_some() { 1 } else if report.mode == Some("check") && report.changed == Some(true) { 2 } else { 0 };
    json.push('\n'); FormatOutput { json, exit_code }
}

#[cfg(test)]
#[path = "../tools/json.rs"]
mod test_json;

#[cfg(test)]
mod tests {
    use super::{test_json::Json, *};
    use std::{fs, path::PathBuf, sync::atomic::{AtomicU64, Ordering}};
    static NEXT: AtomicU64 = AtomicU64::new(0);
    const COMPACT: &str = "processor Main{output y:sample;process{y=0.5;}}";
    const GOLDEN: &str = "processor Main {\n    output y: sample;\n    process {\n        y = 0.5;\n    }\n}\n";
    fn file(raw: &[u8]) -> PathBuf {
        let path = std::env::temp_dir().join(format!("at003-{}-{}.aud", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
        let mut options=fs::OpenOptions::new(); options.write(true).create_new(true); use std::io::Write; options.open(&path).unwrap().write_all(raw).unwrap(); path
    }
    fn report(path: &Path, mode: &str) -> (Json, i32) {
        let output = format(&[OsString::from("format"), path.as_os_str().into(), OsString::from(mode), OsString::from("--format"), OsString::from("json")]);
        assert!(output.json.ends_with('\n')); assert_eq!(output.json.matches('\n').count(), 1); assert!(output.json.len() <= WIRE_LIMIT);
        (Json::parse(&output.json).unwrap(), output.exit_code)
    }
    fn field<'a>(value: &'a Json, key: &str) -> &'a Json { value.get(key).unwrap() }
    fn text<'a>(value: &'a Json, key: &str) -> &'a str { field(value,key).text().unwrap() }
    #[test] fn canonical_golden_is_exact() { assert_eq!(canonical(COMPACT.as_bytes()).unwrap(), GOLDEN); }
    #[test] fn canonical_input_is_idempotent() { assert_eq!(canonical(GOLDEN.as_bytes()).unwrap(), GOLDEN); }
    #[test] fn bom_crlf_and_unicode_comments_are_preserved_as_declared() {
        let source=format!("\u{feff}// λ docs  \r\n{COMPACT}// 尾\r\n"); let out=canonical(source.as_bytes()).unwrap(); assert!(out.starts_with("\u{feff}// λ docs  \n")); assert!(out.ends_with("// 尾\n")); assert!(!out.contains('\r')); assert_eq!(canonical(out.as_bytes()).unwrap(),out);
    }
    #[test] fn literals_operators_and_metadata_tokens_are_exact() {
        let source="processor Main{param p:f32=-0.0 from -1.0 to 1.0 title \"Keep value\" id 8;output y:sample;process{y=p- -1e-3;}}"; let out=canonical(source.as_bytes()).unwrap(); let a=syntax::formatting_tokens(source).unwrap(); let b=syntax::formatting_tokens(&out).unwrap(); assert_eq!(tokens(source,&a),tokens(&out,&b)); assert!(out.contains("p - - 1e-3")); assert!(out.contains("\"Keep value\""));
    }
    #[test] fn comments_stay_in_original_token_gaps() {
        let source="processor // head\nMain{output y:sample;// port\nprocess{y=// expression\n0.5;}}// end"; let out=canonical(source.as_bytes()).unwrap(); assert_eq!(all_comments(source,&syntax::formatting_tokens(source).unwrap()),all_comments(&out,&syntax::formatting_tokens(&out).unwrap())); assert_eq!(canonical(out.as_bytes()).unwrap(),out);
    }
    #[test] fn imports_tables_and_arrays_reparse_without_io() {
        let source="import \"missing.aud\" as A;table T:f32[2]=[0.0,1.0];processor Main{output y:sample;process{y=table_read(T,0);}}"; let out=canonical(source.as_bytes()).unwrap(); syntax::parse_module(&out).unwrap(); assert!(out.contains("\"missing.aud\""));
    }
    #[test] fn malformed_syntax_has_no_edit() { let path=file(b"processor Broken {"); let (value,code)=report(&path,"--preview"); assert_eq!(code,1); assert!(field(&value,"edits").array().is_empty()); assert_eq!(text(&value,"status"),"error"); }
    #[test] fn invalid_utf8_has_no_edit() { let path=file(&[0xff]); let (value,code)=report(&path,"--preview"); assert_eq!(code,1); assert!(field(&value,"edits").array().is_empty()); }
    #[test] fn check_exit_status_and_identity_are_consistent() {
        let path=file(COMPACT.as_bytes()); let (value,code)=report(&path,"--check"); assert_eq!(code,2); assert_eq!(text(&value,"status"),"needs_format"); assert_eq!(text(field(&value,"source"),"sha256"),sha256(COMPACT.as_bytes())); assert!(field(&value,"edits").array().is_empty()); let (value,code)=report(&file(GOLDEN.as_bytes()),"--check"); assert_eq!(code,0); assert_eq!(text(&value,"status"),"ok");
    }
    #[test] fn preview_is_read_only_and_whole_buffer_bound() {
        let path=file(COMPACT.as_bytes()); let (value,code)=report(&path,"--preview"); assert_eq!(code,0); let edits=field(&value,"edits").array(); assert_eq!(edits.len(),1); assert_eq!(text(&edits[0],"replacement"),GOLDEN); assert_eq!(fs::read(&path).unwrap(),COMPACT.as_bytes()); assert_eq!(field(&value,"source_written"),&Json::Bool(false)); assert_eq!(field(&value,"semantics_checked"),&Json::Bool(false)); assert_eq!(field(field(&edits[0],"raw_bytes"),"end").number(),Some(COMPACT.len() as f64));
    }
    #[test] fn usage_duplicates_and_write_option_are_refused() {
        for options in [vec!["--check","--preview"],vec!["--check","--check"],vec!["--write"],vec!["--preview","--format","json"]] { let mut args=vec![OsString::from("format"),OsString::from("missing.aud"),OsString::from("--format"),OsString::from("json")]; args.extend(options.iter().map(OsString::from)); let out=format(&args); assert_eq!(out.exit_code,1); assert_eq!(text(&Json::parse(&out.json).unwrap(),"status"),"error"); }
    }
    #[test] fn oversized_preview_refuses_without_truncated_edit() {
        let source=format!(" //{}\n", "x".repeat(600000)); let path=file(source.as_bytes()); let (check,code)=report(&path,"--check"); assert_eq!(code,2); assert_eq!(text(&check,"status"),"needs_format"); let (preview,code)=report(&path,"--preview"); assert_eq!(code,1); assert!(field(&preview,"edits").array().is_empty()); assert_eq!(text(&field(&preview,"diagnostics").array()[0],"code"),"OUTPUT_LIMIT"); assert_eq!(field(&preview,"truncated"),&Json::Bool(false));
    }
    #[test] fn source_and_identity_bounds_refuse_before_edit() {
        let path=file(&vec![b' ';SOURCE_LIMIT+1]); let (value,code)=report(&path,"--check"); assert_eq!(code,1); assert_eq!(text(&field(&value,"diagnostics").array()[0],"code"),"SOURCE_LIMIT"); let out=format(&["format","long","--check","--format","json"].map(OsString::from).into_iter().enumerate().map(|(i,v)|if i==1{OsString::from("x".repeat(4097))}else{v}).collect::<Vec<_>>()); assert_eq!(out.exit_code,1);
    }
    #[test] fn indentation_expansion_refuses_as_output_limit() {
        let source=format!("processor P{{output y:sample;process{{{}{}{}y=0.0;}}}}", "when true{".repeat(60), "let x=0;".repeat(4500), "}".repeat(60));
        assert!(source.len()<SOURCE_LIMIT); assert!(matches!(canonical(source.as_bytes()),Err(FormatFailure::OutputLimit(_))));
    }
    #[test] fn representative_program_dump_is_preserved() {
        fn semantic_ir(mut program: crate::ir::Program) -> String {
            for node in &mut program.nodes { node.span=Span::default(); }
            for state in &mut program.states { state.span=Span::default(); }
            for param in &mut program.params { param.span=Span::default(); }
            for write in &mut program.writes { write.span=Span::default(); }
            for delay in &mut program.delays { delay.span=Span::default(); }
            for write in &mut program.delay_writes { write.span=Span::default(); }
            for voice in &mut program.voices { voice.span=Span::default(); }
            if let Some(completion)=&mut program.completion { completion.span=Span::default(); }
            format!("{program:?}")
        }
        for source in [COMPACT,include_str!("../examples/gain.aud"),"processor P{state s:f32=0.0;output y:sample;process{s<-s+0.125;y=s;}}"] { let out=canonical(source.as_bytes()).unwrap(); assert_eq!(semantic_ir(crate::compile(source,None).unwrap()),semantic_ir(crate::compile(&out,None).unwrap())); }
        assert_ne!(semantic_ir(crate::compile(COMPACT,None).unwrap()),semantic_ir(crate::compile(&COMPACT.replace("0.5","0.75"),None).unwrap()));
    }
}
