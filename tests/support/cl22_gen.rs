#![allow(dead_code)]

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Ty { F, I, B }

impl Ty {
    fn word(self) -> &'static str { match self { Ty::F => "f32", Ty::I => "i32", Ty::B => "bool" } }
}

pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Self { Rng(seed) }

    pub fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    pub fn below(&mut self, n: usize) -> usize { (self.next() % n.max(1) as u64) as usize }

    pub fn range(&mut self, lo: i64, hi: i64) -> i64 { lo + (self.next() % ((hi - lo + 1) as u64)) as i64 }

    pub fn chance(&mut self, percent: u32) -> bool { self.below(100) < percent as usize }

    pub fn pick<T: Clone>(&mut self, items: &[T]) -> T { items[self.below(items.len())].clone() }

    pub fn weighted(&mut self, weights: &[u32]) -> usize {
        let total: u32 = weights.iter().sum();
        let mut roll = self.below(total as usize) as u32;
        for (index, weight) in weights.iter().enumerate() {
            if roll < *weight { return index; }
            roll -= weight;
        }
        weights.len() - 1
    }

    pub fn unit(&mut self) -> f64 { (self.next() >> 11) as f64 / 9_007_199_254_740_992.0 }
}

#[derive(Clone, Default)]
struct Scope {
    names: Vec<(String, Ty)>,
    voice: bool,
}

impl Scope {
    fn add(&mut self, name: &str, ty: Ty) { self.names.push((name.to_string(), ty)); }
    fn of(&self, ty: Ty) -> Vec<String> { self.names.iter().filter(|(_, t)| *t == ty).map(|(n, _)| n.clone()).collect() }
}

struct Kid {
    name: String,
    inputs: Vec<(String, Ty)>,
    outputs: Vec<(String, Ty)>,
    rest: bool,
    delay: bool,
}

pub struct Generated {
    pub source: String,
    pub features: Vec<String>,
}

struct Gen {
    rng: Rng,
    size: u32,
    tables: Vec<(String, usize)>,
    local: u32,
    features: Vec<String>,
}

pub fn generate(seed: u64, size: u32) -> String { generate_with_features(seed, size).source }

pub fn generate_with_features(seed: u64, size: u32) -> Generated {
    let mut gen = Gen { rng: Rng::new(seed), size: size.clamp(1, 8), tables: Vec::new(), local: 0, features: Vec::new() };
    let source = gen.program();
    Generated { source, features: gen.features }
}

impl Gen {
    fn depth(&self) -> u32 { 1 + (self.size + 1) / 2 }

    fn fresh(&mut self, prefix: &str) -> String {
        self.local += 1;
        format!("{prefix}{}", self.local)
    }

    fn feature(&mut self, name: String) {
        if !self.features.contains(&name) { self.features.push(name); }
    }

    fn lit_f(&mut self) -> String {
        match self.rng.weighted(&[6, 4, 1]) {
            0 => format!("{:.3}", self.rng.unit() * 8.0 - 4.0),
            1 => self.rng.pick(&["0.0", "1.0", "-1.0", "0.5", "2.0", "0.25", "0.001", "-0.5", "3.0"]).to_string(),
            _ => self.rng.pick(&["3.0e9", "-3.0e9", "16777216.0", "1e-30", "65536.0", "1e30", "-0.0"]).to_string(),
        }
    }

    fn lit_i(&mut self) -> String {
        match self.rng.weighted(&[6, 2, 1, 2]) {
            0 => self.rng.range(-40, 40).to_string(),
            1 => {
                let mask = self.rng.pick(&[0xFu32, 0xFF, 0xFFFF, 0x7FFF_FFFF, 0xFFFF_FFFF]);
                format!("0x{:X}", self.rng.next() as u32 & mask)
            }
            2 => format!("0b{:b}", self.rng.below(512)),
            _ => self.rng.pick(&["0x8000_0000", "0x7FFF_FFFF", "31", "32", "33", "1", "0", "-1", "65537", "1013904223"]).to_string(),
        }
    }

    fn leaf(&mut self, scope: &Scope, ty: Ty) -> String {
        let names = scope.of(ty);
        if !names.is_empty() && self.rng.chance(70) { return self.rng.pick(&names); }
        match ty {
            Ty::F => if self.rng.chance(8) { "sample_rate".to_string() } else { self.lit_f() },
            Ty::I => if scope.voice && self.rng.chance(35) {
                self.feature("voice_index".into());
                self.rng.pick(&["voice_index()", "voice_count()"]).to_string()
            } else { self.lit_i() },
            Ty::B => self.rng.pick(&["true", "false"]).to_string(),
        }
    }

    fn expr(&mut self, scope: &Scope, ty: Ty, depth: u32) -> String {
        match ty { Ty::F => self.f(scope, depth), Ty::I => self.i(scope, depth), Ty::B => self.b(scope, depth) }
    }

    fn f(&mut self, scope: &Scope, depth: u32) -> String {
        if depth == 0 || self.rng.chance(15) { return self.leaf(scope, Ty::F); }
        let d = depth - 1;
        let tables = if self.tables.is_empty() { 0 } else { 7 };
        match self.rng.weighted(&[20, 6, 6, 4, 6, 6, tables, 3, 2]) {
            0 => {
                let op = self.rng.pick(&["+", "-", "*", "/"]);
                format!("({} {op} {})", self.f(scope, d), self.f(scope, d))
            }
            1 => { let name = self.rng.pick(&["sqrt", "abs"]); format!("{name}({})", self.f(scope, d)) }
            2 => { let name = self.rng.pick(&["min", "max"]); format!("{name}({}, {})", self.f(scope, d), self.f(scope, d)) }
            3 => {
                let lo = self.rng.unit() * 4.0 - 2.0;
                let hi = lo + self.rng.unit() * 3.0;
                format!("clamp({}, {lo:.3}, {hi:.3})", self.f(scope, d))
            }
            4 => format!("to_f32({})", self.i(scope, d)),
            5 => format!("select({}, {}, {})", self.b(scope, d), self.f(scope, d), self.f(scope, d)),
            6 => self.table(scope, d),
            7 => { let name = self.rng.pick(&["sin2pi", "tanh", "exp2", "log2", "sin"]); format!("{name}({})", self.f(scope, d)) }
            _ => format!("(-({}))", self.f(scope, d)),
        }
    }

    fn table(&mut self, scope: &Scope, d: u32) -> String {
        let (name, _) = self.rng.pick(&self.tables.clone());
        match self.rng.below(4) {
            0 => format!("table_read({name}, {})", self.i(scope, d)),
            1 => format!("table_read_wrap({name}, {})", self.i(scope, d)),
            2 => format!("table_lerp_wrap({name}, {}, {})", self.i(scope, d), self.f(scope, d)),
            _ => format!("table_cycle({name}, {})", self.f(scope, d)),
        }
    }

    fn i(&mut self, scope: &Scope, depth: u32) -> String {
        if depth == 0 || self.rng.chance(15) { return self.leaf(scope, Ty::I); }
        let d = depth - 1;
        match self.rng.weighted(&[12, 10, 5, 5, 4, 3, 3, 5, 5, 2]) {
            0 => { let op = self.rng.pick(&["+", "-", "*"]); format!("({} {op} {})", self.i(scope, d), self.i(scope, d)) }
            1 => { let op = self.rng.pick(&["&", "|", "^"]); format!("({} {op} {})", self.i(scope, d), self.i(scope, d)) }
            2 => { let op = self.rng.pick(&["<<", ">>", ">>>"]); format!("({} {op} {})", self.i(scope, d), self.i(scope, d)) }
            3 => { let op = self.rng.pick(&["<<", ">>", ">>>"]); format!("({} {op} {})", self.i(scope, d), self.rng.range(0, 40)) }
            4 => { let name = self.rng.pick(&["min", "max"]); format!("{name}({}, {})", self.i(scope, d), self.i(scope, d)) }
            5 => format!("abs({})", self.i(scope, d)),
            6 => format!("(!({}))", self.i(scope, d)),
            7 => if self.rng.chance(50) { format!("to_i32({})", self.f(scope, d)) } else {
                let scale = self.rng.pick(&["1.0", "100.0", "65536.0", "3.0e9", "0.001"]);
                format!("to_i32({} * {scale})", self.f(scope, d))
            },
            8 => format!("select({}, {}, {})", self.b(scope, d), self.i(scope, d), self.i(scope, d)),
            _ => {
                let lo = self.rng.range(-100, 100);
                let hi = lo + self.rng.range(0, 200);
                format!("clamp({}, {lo}, {hi})", self.i(scope, d))
            }
        }
    }

    fn b(&mut self, scope: &Scope, depth: u32) -> String {
        if depth == 0 || self.rng.chance(10) { return self.leaf(scope, Ty::B); }
        let d = depth - 1;
        match self.rng.weighted(&[6, 6, 3, 2]) {
            0 => { let op = self.rng.pick(&["<", "<=", ">", ">=", "==", "!="]); format!("({} {op} {})", self.f(scope, d), self.f(scope, d)) }
            1 => { let op = self.rng.pick(&["<", "<=", ">", ">=", "==", "!="]); format!("({} {op} {})", self.i(scope, d), self.i(scope, d)) }
            2 => { let op = self.rng.pick(&["&&", "||"]); format!("({} {op} {})", self.b(scope, d), self.b(scope, d)) }
            _ => format!("(!({}))", self.b(scope, d)),
        }
    }

    fn ty(&mut self, f: u32, i: u32, b: u32) -> Ty {
        [Ty::F, Ty::I, Ty::B][self.rng.weighted(&[f, i, b])]
    }

    fn init(&mut self, ty: Ty, voice: bool) -> String {
        if voice && self.rng.chance(40) {
            self.feature("voice_index".into());
            return match ty {
                Ty::F => format!("{} * to_f32(voice_index()) + {}", self.lit_f(), self.lit_f()),
                Ty::I => format!("voice_index() * {} + voice_count()", self.rng.range(-9, 9)),
                Ty::B => "voice_index() > 1".to_string(),
            };
        }
        match ty { Ty::F => self.lit_f(), Ty::I => self.lit_i(), Ty::B => self.rng.pick(&["true", "false"]).to_string() }
    }

    fn update(&mut self, scope: &Scope, name: &str, ty: Ty) -> String {
        let depth = self.depth();
        let value = self.expr(scope, ty, depth);
        if ty == Ty::F {
            match self.rng.below(3) {
                0 => return format!("        {name} <- clamp({value}, -4.0, 4.0);\n"),
                1 => return format!("        {name} <- {name} * 0.5 + {value} * 0.25;\n"),
                _ => {}
            }
        }
        format!("        {name} <- {value};\n")
    }

    fn lets(&mut self, scope: &mut Scope, count: u32, out: &mut String) {
        for _ in 0..count {
            let ty = self.ty(6, 3, 1);
            let depth = self.depth();
            let value = self.expr(scope, ty, depth);
            let name = self.fresh("l");
            out.push_str(&format!("        let {name} = {value};\n"));
            scope.add(&name, ty);
        }
    }

    fn call_args(&mut self, scope: &Scope, inputs: &[(String, Ty)], lists: usize) -> String {
        let named = self.rng.chance(50);
        let mut parts = Vec::new();
        for (name, ty) in inputs {
            let depth = self.depth().saturating_sub(1);
            let value = if lists > 0 && self.rng.chance(50) {
                self.feature("per_voice_list".into());
                let items: Vec<String> = (0..lists).map(|_| self.expr(scope, *ty, depth)).collect();
                format!("[{}]", items.join(", "))
            } else { self.expr(scope, *ty, depth) };
            parts.push(if named { format!("{name}: {value}") } else { value });
        }
        parts.join(", ")
    }

    fn bind(&mut self, scope: &mut Scope, callee: &str, args: &str, outputs: &[(String, Ty)], prefix: &str) -> String {
        if outputs.len() == 1 {
            let name = self.fresh(prefix);
            scope.add(&name, outputs[0].1);
            return format!("        let {name} = {callee}({args});\n");
        }
        let mut binders = Vec::new();
        for (index, (_, ty)) in outputs.iter().enumerate() {
            if index > 0 && self.rng.chance(20) { binders.push("_".to_string()); continue; }
            let name = self.fresh(prefix);
            scope.add(&name, *ty);
            binders.push(name);
        }
        format!("        let ({}) = {callee}({args});\n", binders.join(", "))
    }

    fn kid(&mut self, name: &str, allow_delay: bool, rest: bool) -> (Kid, String) {
        let mut text = format!("processor {name} {{\n");
        let mut scope = Scope::default();
        let mut rest_scope = Scope::default();
        let mut inputs = Vec::new();
        for k in 0..self.rng.range(1, 3) {
            let ty = if k == 0 { Ty::F } else { self.ty(6, 2, 1) };
            let port = format!("a{k}");
            text.push_str(&format!("    input {port}: {};\n", ty.word()));
            scope.add(&port, ty);
            inputs.push((port, ty));
        }
        if self.rng.chance(30) {
            let value = self.lit_f();
            text.push_str(&format!("    param q0: f32 = {value};\n"));
            scope.add("q0", Ty::F);
            rest_scope.add("q0", Ty::F);
        }
        let mut states = Vec::new();
        for k in 0..self.rng.range(1, 3) {
            let ty = self.ty(5, 3, 1);
            let value = self.init(ty, false);
            let slot = format!("c{k}");
            text.push_str(&format!("    state {slot}: {} = {value};\n", ty.word()));
            scope.add(&slot, ty);
            rest_scope.add(&slot, ty);
            states.push((slot, ty));
        }
        let delay = allow_delay && !rest && self.rng.chance(25);
        let capacity = self.rng.pick(&[1usize, 3, 16, 200]);
        if delay {
            self.feature("child_delay".into());
            text.push_str("    state ck: i32 = 0;\n");
            text.push_str(&format!("    delay z: sample[{capacity}];\n"));
            scope.add("ck", Ty::I);
        }
        let mut outputs = Vec::new();
        for k in 0..self.rng.range(1, 2) {
            let ty = if k == 0 || rest { Ty::F } else { self.ty(5, 1, 0) };
            let port = format!("r{k}");
            text.push_str(&format!("    output {port}: {};\n", ty.word()));
            outputs.push((port, ty));
        }
        if rest {
            let depth = self.depth().min(3);
            let condition = self.b(&rest_scope, depth);
            text.push_str(&format!("    rest when {condition};\n"));
        }
        text.push_str("    process {\n");
        if delay {
            let tap = self.fresh("tz");
            text.push_str(&format!("        let {tap} = tap(z, (ck & {}) + 1);\n", capacity.next_power_of_two() * 2 - 1));
            text.push_str("        ck <- ck + 1;\n");
            scope.add(&tap, Ty::F);
        }
        let count = self.rng.range(1, self.size as i64) as u32;
        self.lets(&mut scope, count, &mut text);
        if delay {
            let depth = self.depth();
            let value = self.f(&scope, depth);
            text.push_str(&format!("        z <- {value};\n"));
        }
        for (slot, ty) in states {
            if self.rng.chance(85) { let line = self.update(&scope, &slot, ty); text.push_str(&line); }
        }
        for (port, ty) in &outputs {
            let depth = self.depth();
            let value = self.expr(&scope, *ty, depth);
            text.push_str(&format!("        {port} = {value};\n"));
        }
        text.push_str("    }\n}\n\n");
        (Kid { name: name.to_string(), inputs, outputs, rest, delay }, text)
    }

    fn voice(&mut self, kid: Option<&Kid>, outputs: usize, delay: bool) -> (Vec<(String, Ty)>, String) {
        let mut text = "processor Voice {\n".to_string();
        let mut scope = Scope { voice: true, ..Scope::default() };
        let mut inputs = Vec::new();
        for k in 0..self.rng.range(1, 3) {
            let ty = if k == 0 { Ty::F } else { self.ty(6, 2, 1) };
            let port = format!("u{k}");
            text.push_str(&format!("    input {port}: {};\n", ty.word()));
            scope.add(&port, ty);
            inputs.push((port, ty));
        }
        for k in 0..self.rng.weighted(&[3, 2, 1]) {
            self.feature("notes".into());
            let value = self.lit_f();
            text.push_str(&format!("    note n{k}: f32 = {value};\n"));
            scope.add(&format!("n{k}"), Ty::F);
        }
        if self.rng.chance(30) {
            let value = self.lit_f();
            text.push_str(&format!("    param vq: f32 = {value};\n"));
            scope.add("vq", Ty::F);
        }
        let mut states = Vec::new();
        for k in 0..self.rng.range(1, 3) {
            let ty = self.ty(5, 3, 1);
            let value = self.init(ty, true);
            let slot = format!("w{k}");
            text.push_str(&format!("    state {slot}: {} = {value};\n", ty.word()));
            scope.add(&slot, ty);
            states.push((slot, ty));
        }
        if let Some(kid) = kid { text.push_str(&format!("    node vk: {};\n", kid.name)); }
        if delay {
            self.feature("delay_in_voice".into());
            text.push_str("    state vck: i32 = 0;\n    delay vz: sample[8];\n");
            scope.add("vck", Ty::I);
        }
        for k in 0..outputs { text.push_str(&format!("    output y{k}: sample;\n")); }
        if !delay && self.rng.chance(55) {
            self.feature("rest".into());
            let mut rest_scope = scope.clone();
            if kid.is_some_and(|kid| kid.rest) {
                self.feature("resting".into());
                rest_scope.add("resting(vk)", Ty::B);
                rest_scope.add("resting(vk)", Ty::B);
            }
            let depth = self.depth().min(3);
            let condition = self.b(&rest_scope, depth);
            text.push_str(&format!("    rest when {condition};\n"));
        }
        text.push_str("    process {\n");
        if delay {
            let tap = self.fresh("tv");
            text.push_str(&format!("        let {tap} = tap(vz, (vck & 7) + 1);\n        vck <- vck + 1;\n"));
            scope.add(&tap, Ty::F);
        }
        let before = self.rng.range(0, self.size as i64) as u32;
        self.lets(&mut scope, before, &mut text);
        if let Some(kid) = kid {
            let args = self.call_args(&scope, &kid.inputs, 0);
            let line = self.bind(&mut scope, "vk", &args, &kid.outputs, "m");
            text.push_str(&line);
        }
        let after = self.rng.range(1, self.size as i64) as u32;
        self.lets(&mut scope, after, &mut text);
        if delay {
            let depth = self.depth();
            let value = self.f(&scope, depth);
            text.push_str(&format!("        vz <- {value};\n"));
        }
        for (slot, ty) in states {
            if self.rng.chance(85) { let line = self.update(&scope, &slot, ty); text.push_str(&line); }
        }
        for k in 0..outputs {
            let depth = self.depth();
            let value = self.f(&scope, depth);
            text.push_str(&format!("        y{k} = {value};\n"));
        }
        text.push_str("    }\n}\n\n");
        (inputs, text)
    }

    fn table_decl(&mut self, name: &str, length: usize) -> String {
        let mut words = Vec::with_capacity(length);
        for _ in 0..length {
            words.push(if self.rng.chance(10) {
                self.rng.pick(&["-0.0", "0.0", "16777216.0", "-8388608.5", "0.000001", "1.0"]).to_string()
            } else { format!("{:.6}", self.rng.range(-128, 128) as f64 / 64.0) });
        }
        format!("table {name}: f32[{length}] = [{}];\n", words.join(", "))
    }

    fn program(&mut self) -> String {
        let mut head = String::new();
        if self.rng.chance(35) {
            self.feature("tables".into());
            for k in 0..self.rng.range(1, 2) {
                let length = self.rng.pick(&[1usize, 2, 3, 5, 8, 16, 33, 64, 257]);
                let name = format!("tab{k}");
                head.push_str(&self.table_decl(&name, length));
                self.tables.push((name, length));
            }
            head.push('\n');
        }
        let kinds = self.rng.weighted(&[5, 4, 2]);
        let mut kids = Vec::new();
        for k in 0..kinds {
            self.feature("nodes".into());
            let rest = self.rng.chance(20);
            let (kid, text) = self.kid(&format!("Kid{k}"), true, rest);
            head.push_str(&text);
            kids.push(kid);
        }
        let voices = self.rng.chance(50);
        let voice_count = self.rng.pick(&[1usize, 2, 3, 4, 5, 8]);
        let voice_outputs = if self.rng.chance(30) { 2 } else { 1 };
        let mut voice_inputs = Vec::new();
        if voices {
            self.feature("voices".into());
            let voice_kid = if self.rng.chance(50) {
                let rest = self.rng.chance(60);
                let (kid, text) = self.kid("VoiceKid", false, rest);
                head.push_str(&text);
                Some(kid)
            } else { None };
            let delay = self.rng.chance(4);
            let (inputs, text) = self.voice(voice_kid.as_ref(), voice_outputs, delay);
            head.push_str(&text);
            voice_inputs = inputs;
        }

        let mut text = "processor Main {\n".to_string();
        let mut scope = Scope::default();
        let input_count = self.rng.weighted(&[3, 4, 2, 1, 1]);
        let output_count = 1 + self.rng.weighted(&[5, 3, 1, 1]);
        self.feature(format!("inputs{input_count}"));
        self.feature(format!("outputs{output_count}"));
        for k in 0..input_count {
            text.push_str(&format!("    input i{k}: sample;\n"));
            scope.add(&format!("i{k}"), Ty::F);
        }
        for k in 0..self.rng.weighted(&[3, 2, 1]) {
            self.feature("params".into());
            let value = self.lit_f();
            text.push_str(&format!("    param p{k}: f32 = {value};\n"));
            scope.add(&format!("p{k}"), Ty::F);
        }
        text.push_str("    state ph: f32 = 0.0;\n    state cnt: i32 = 0;\n");
        scope.add("ph", Ty::F);
        scope.add("cnt", Ty::I);
        let mut states = Vec::new();
        for k in 0..self.rng.range(1, 3) {
            let ty = self.ty(5, 3, 1);
            let value = self.init(ty, false);
            let slot = format!("s{k}");
            text.push_str(&format!("    state {slot}: {} = {value};\n", ty.word()));
            scope.add(&slot, ty);
            states.push((slot, ty));
        }
        let mut delays = Vec::new();
        for k in 0..self.rng.weighted(&[6, 3, 1]) {
            self.feature("delays".into());
            let capacity = self.rng.pick(&[1usize, 2, 7, 64, 1000, 4800]);
            text.push_str(&format!("    delay d{k}: sample[{capacity}];\n"));
            delays.push((format!("d{k}"), capacity));
        }
        let mut nodes = Vec::new();
        for (index, kid) in kids.iter().enumerate() {
            let copies = if self.rng.chance(25) { 2 } else { 1 };
            for copy in 0..copies {
                let node = format!("k{index}{copy}");
                text.push_str(&format!("    node {node}: {};\n", kid.name));
                nodes.push((node, index));
            }
        }
        if voices { text.push_str(&format!("    voices v: Voice[{voice_count}];\n")); }
        for k in 0..output_count { text.push_str(&format!("    output o{k}: sample;\n")); }
        text.push_str("    process {\n");
        let freq = 55.0 + self.rng.unit() * 2000.0;
        let step = self.rng.pick(&[1, 3, 7, 65537, 1013904223]);
        text.push_str(&format!("        let phn = ph + {freq:.1} / sample_rate;\n        ph <- select(phn >= 1.0, phn - 1.0, phn);\n        cnt <- cnt + {step};\n"));
        scope.add("phn", Ty::F);
        for (delay, capacity) in &delays {
            for _ in 0..self.rng.range(1, 2) {
                let depth = self.depth().saturating_sub(1);
                let distance = match self.rng.weighted(&[3, 2, 4, 3]) {
                    0 => { self.feature("constant_tap".into()); self.rng.range(1, *capacity as i64).to_string() }
                    1 => { self.feature("constant_tap".into()); format!("{:.1}", 1.0 + self.rng.unit() * (*capacity as f64 - 1.0)) }
                    2 => {
                        self.feature("computed_tap".into());
                        if self.rng.chance(50) { format!("({} + (cnt & {}))", self.i(&scope, depth), capacity) } else { format!("({} ^ cnt)", self.i(&scope, depth)) }
                    }
                    _ => { self.feature("computed_tap".into()); format!("({} + ph * {}.0)", self.f(&scope, depth), capacity) }
                };
                let name = self.fresh("tp");
                text.push_str(&format!("        let {name} = tap({delay}, {distance});\n"));
                scope.add(&name, Ty::F);
            }
        }
        let mut items: Vec<usize> = (0..nodes.len()).collect();
        if voices { items.push(usize::MAX); }
        let lets = 1 + self.size;
        for _ in 0..lets { items.push(usize::MAX - 1); }
        for k in (1..items.len()).rev() { let j = self.rng.below(k + 1); items.swap(k, j); }
        for item in items {
            if item == usize::MAX - 1 {
                self.lets(&mut scope, 1, &mut text);
            } else if item == usize::MAX {
                let args = self.call_args(&scope, &voice_inputs, voice_count);
                let outputs: Vec<(String, Ty)> = (0..voice_outputs).map(|k| (format!("y{k}"), Ty::F)).collect();
                let line = self.bind(&mut scope, "v", &args, &outputs, "vy");
                text.push_str(&line);
            } else {
                let (node, kind) = nodes[item].clone();
                let args = self.call_args(&scope, &kids[kind].inputs, 0);
                let outputs = kids[kind].outputs.clone();
                let line = self.bind(&mut scope, &node, &args, &outputs, "kr");
                text.push_str(&line);
            }
        }
        for (delay, _) in &delays {
            let depth = self.depth();
            let value = self.f(&scope, depth);
            text.push_str(&format!("        {delay} <- {value};\n"));
        }
        for (slot, ty) in states {
            if self.rng.chance(85) { let line = self.update(&scope, &slot, ty); text.push_str(&line); }
        }
        let heard: Vec<String> = scope.of(Ty::F).into_iter()
            .filter(|name| ["kr", "vy", "tp", "l", "i"].iter().any(|prefix| name.starts_with(prefix))).collect();
        for k in 0..output_count {
            let depth = self.depth();
            let mut value = self.f(&scope, depth);
            if !heard.is_empty() && self.rng.chance(75) {
                value = format!("clamp({value}, -2.0, 2.0) * 0.5");
                for _ in 0..self.rng.range(1, 3) {
                    let name = self.rng.pick(&heard);
                    let weight = self.rng.pick(&["0.25", "0.125", "-0.3", "0.5"]);
                    value.push_str(&format!(" + {name} * {weight}"));
                }
            }
            let name = self.fresh("out");
            text.push_str(&format!("        let {name} = {value};\n        o{k} = select(abs({name}) <= 1.0e30, {name}, 0.0);\n"));
        }
        text.push_str("    }\n}\n");
        if kids.iter().any(|kid| kid.delay) { self.feature("child_delay".into()); }
        head + &text
    }
}
