// Claude's probe: print each node's owner, rate and operation, and the voice metadata.
fn main() {
    let path = std::env::args().nth(1).expect("source");
    let source = std::fs::read_to_string(&path).unwrap();
    let program = musicalqlang::compile(&source, None).map_err(|e| e.diagnostic("source", &source)).unwrap();
    for (i, n) in program.nodes.iter().enumerate() {
        println!("{i:5} {:<14} {:?} {:?} {:?}", n.owner.as_deref().unwrap_or("-"), n.rate, n.ty, n.op);
    }
    for (i, w) in program.writes.iter().enumerate() { println!("write {i}: slot {} <- v{} owner {}", w.slot, w.value, w.owner); }
    for (i, s) in program.states.iter().enumerate() { println!("state {i}: {} owner {}", s.name, s.owner); }
    for (i, s) in program.params.iter().enumerate() { println!("param {i}: {} owner {}", s.name, s.owner); }
    for g in &program.voices {
        println!("group {} processor {} sum v{} shared {:?} notes {:?}", g.name, g.processor, g.sums[0], g.shared, g.notes);
        for v in &g.voices { println!("  voice {} states {:?} output v{} rest {:?}", v.owner, v.states, v.outputs[0], v.rest); }
    }
    println!("output v{}", program.outputs[0].node);
}
