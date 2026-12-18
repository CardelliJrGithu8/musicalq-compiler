//! Independent raw-byte admission for the bounded C035 private-body fixtures.
//! No emitter listing is consumed, no machine code is run, and no public module
//! or processing/publication/lifecycle capability follows from this audit.
use crate::Result;
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Value { State(usize), Parameter(usize), Word(u32) }
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Expected {
    pub state_initial: Vec<u32>,
    pub parameter_initial: Vec<u32>,
    pub values: Vec<Value>,
    pub writes: Vec<(usize, usize)>,
    pub output: usize,
    pub complete: usize,
    pub on_token: usize,
    pub off_token: usize,
    pub saved_mode_offset: u32,
    pub mode_offset: u32,
    pub report_offset: u32,
    pub context_words: usize,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Audit {
    pub instructions: usize,
    pub branches: usize,
    pub interpreted_cases: usize,
    pub interpreted_frames: usize,
    pub instruction_offsets: Vec<usize>,
    pub immediate_offsets: Vec<usize>,
    pub memory_displacement_offsets: Vec<usize>,
    pub branch_condition_offsets: Vec<usize>,
}
impl Audit {
    pub fn json(&self) -> String {
        format!("{{\"schema\":1,\"kind\":\"C035-native-private-body-audit\",\"instructions\":{},\"branches\":{},\"interpreted_cases\":{},\"interpreted_frames\":{},\"complete_owned_bytes\":true,\"virtual_memory_only\":true,\"public_module_cells\":0}}", self.instructions,self.branches,self.interpreted_cases,self.interpreted_frames)
    }
}
fn bad(detail: impl std::fmt::Display) -> String { format!("completion body audit: {detail}") }
fn require(ok: bool, detail: &str) -> Result<()> { if ok { Ok(()) } else { Err(bad(detail)) } }
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Memory { base: usize, displacement: u32 }
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Op {
    Load { register: usize, memory: Memory, wide: bool },
    Store { register: usize, memory: Memory },
    LoadBits { register: usize, memory: Memory },
    StoreBits { register: usize, memory: Memory },
    Immediate { memory: Memory, value: u32 },
    Mxcsr { load: bool, memory: Memory },
    Test(usize), ShiftEax, OrEax(u8), Add { register: usize, value: u8 }, Decrement(usize),
    Branch { equal: bool, target: usize }, Return,
}
#[derive(Clone, Debug)]
struct Instruction { start: usize, end: usize, op: Op }
struct Decoder<'a> {
    bytes: &'a [u8], at: usize,
    immediates: Vec<usize>, displacements: Vec<usize>, conditions: Vec<usize>,
}
impl Decoder<'_> {
    fn byte(&mut self) -> Result<u8> {
        let result = *self.bytes.get(self.at).ok_or_else(|| bad("truncated instruction"))?;
        self.at += 1; Ok(result)
    }
    fn word(&mut self, immediate: bool) -> Result<u32> {
        let end = self.at.checked_add(4).ok_or_else(|| bad("word overflow"))?;
        let data = self.bytes.get(self.at..end).ok_or_else(|| bad("truncated word"))?;
        if immediate { self.immediates.push(self.at); } else { self.displacements.push(self.at); }
        self.at = end; Ok(u32::from_le_bytes(data.try_into().unwrap()))
    }
    fn memory(&mut self, rex: u8) -> Result<(usize, Memory)> {
        let m = self.byte()?;
        require(m >> 6 == 2 && m & 7 != 4, "only explicit disp32 memory without SIB is admitted")?;
        let reg = usize::from((m >> 3 & 7) | ((rex >> 2 & 1) << 3));
        let base = usize::from((m & 7) | ((rex & 1) << 3));
        require(matches!(base,1|2|8|10), "unowned memory base")?;
        let displacement = self.word(false)?;
        require(displacement <= 4096, "negative or excessive memory displacement")?;
        Ok((reg, Memory { base, displacement }))
    }
    fn instruction(&mut self) -> Result<Instruction> {
        let start = self.at;
        let mut first = self.byte()?;
        let scalar = first == 0xf3;
        if scalar { first = self.byte()?; }
        let rex = if (0x40..=0x4f).contains(&first) { let r=first; first=self.byte()?; r } else { 0x40 };
        let wide = rex & 8 != 0;
        let op = if scalar {
            require(!wide && first == 0x0f, "unowned scalar prefix")?;
            let opcode=self.byte()?;
            require(matches!(opcode,0x10|0x11), "floating arithmetic/conversion or unknown SSE operation")?;
            let (register,memory)=self.memory(rex)?;
            require(register < 6, "nonvolatile SSE register")?;
            if opcode==0x10 {Op::LoadBits{register,memory}} else {Op::StoreBits{register,memory}}
        } else { match first {
            0x8b|0x89 => {
                let (register,memory)=self.memory(rex)?;
                require(matches!(register,0|1|2|8|9|10|11), "nonvolatile or stack GPR")?;
                if first==0x8b {Op::Load{register,memory,wide}} else { require(!wide,"wide store refused")?; Op::Store{register,memory} }
            }
            0xc7 => { require(rex==0x40,"unexpected immediate prefix")?; let (reg,memory)=self.memory(rex)?;
                require(reg==0,"unexpected immediate operation")?; Op::Immediate{memory,value:self.word(true)?} }
            0x0f => { let second=self.byte()?; match second {
                0xae => { require(rex==0x40,"unexpected MXCSR prefix")?; let (operation,memory)=self.memory(rex)?;
                    require(matches!(operation,2|3) && memory.base==1,"unknown FP/system instruction")?;
                    Op::Mxcsr{load:operation==2,memory} }
                0x84|0x85 => { require(rex==0x40,"unexpected branch prefix")?; self.conditions.push(self.at-1);
                    let displacement=self.word(true)? as i32;
                    let target=(self.at as i64).checked_add(i64::from(displacement)).ok_or_else(||bad("branch overflow"))?;
                    require(target>=0 && target < self.bytes.len() as i64,"branch outside owned code")?;
                    Op::Branch{equal:second==0x84,target:target as usize} }
                _ => return Err(bad("unknown integer/system opcode")),
            }}
            0x85 => { require(!wide,"wide frame test refused")?; let m=self.byte()?;
                let a=usize::from((m>>3&7)|((rex>>2&1)<<3)); let b=usize::from((m&7)|((rex&1)<<3));
                require(m>>6==3 && a==b && a==11,"only frame-count self-test admitted")?; Op::Test(a) }
            0xd1 => { require(rex==0x40 && self.byte()?==0xe0,"only shl eax,1 admitted")?; Op::ShiftEax }
            0x83 => { let m=self.byte()?; self.immediates.push(self.at); let value=self.byte()?;
                if rex==0x40 && m==0xc8 { require(value==1,"only canonical VALID flag OR admitted")?; Op::OrEax(value) } else {
                    let reg=usize::from((m&7)|((rex&1)<<3));
                    require(wide && m>>3==0x18 && reg==10,"only output-pointer add admitted")?;
                    Op::Add{register:reg,value}
                }
            }
            0xff => { let m=self.byte()?; let reg=usize::from((m&7)|((rex&1)<<3));
                require(!wide && m>>3==0x19 && reg==11,"only frame decrement admitted")?; Op::Decrement(reg) }
            0xc3 => { require(rex==0x40,"prefixed return refused")?; Op::Return }
            _ => return Err(bad(format!("unknown/call/stack opcode {first:02x}"))),
        }};
        Ok(Instruction{start,end:self.at,op})
    }
}
fn validate_expected(e:&Expected)->Result<()> {
    let s=e.state_initial.len(); let v=e.values.len();
    require((1..=2).contains(&s) && e.parameter_initial.len()==2 && (1..=16).contains(&v),"outside bounded fixture dimensions")?;
    require(e.context_words==s+v+6 && e.saved_mode_offset==((s+v)*4) as u32
        && e.mode_offset==e.saved_mode_offset+4 && e.report_offset==e.saved_mode_offset+8,"independent context formula differs")?;
    require(e.context_words*4<4096,"context bound")?;
    for value in &e.values { match value {
        Value::State(i)=>require(*i<s,"state value bound")?,
        Value::Parameter(i)=>require(*i<2,"parameter value bound")?, Value::Word(_)=>{}
    }}
    for i in [e.output,e.complete,e.on_token,e.off_token] { require(i<v,"root bound")?; }
    require(e.values[e.output]==Value::Word(0),"this independent oracle admits only literal positive-zero audio")?;
    let mut written=vec![false;s];
    for &(slot,value) in &e.writes {require(slot<s && value<v && !written[slot],"write bound/duplicate")?;written[slot]=true;}
    Ok(())
}
fn shape(code:&[Instruction],e:&Expected)->Result<()> {
    require(code.len()>=16,"short body")?;
    let last=code.last().unwrap();
    require(last.op==Op::Return && code.iter().filter(|i|i.op==Op::Return).count()==1,"unique terminal return")?;
    require(code[0].op==Op::Load{register:11,memory:Memory{base:8,displacement:16},wide:false}
        && code[1].op==Op::Test(11)
        && code[2].op==Op::Branch{equal:true,target:last.start},"zero branch must precede all context/parameter/output/MXCSR access")?;
    require(code[3].op==Op::Mxcsr{load:false,memory:Memory{base:1,displacement:e.saved_mode_offset}}
        && code[4].op==Op::Immediate{memory:Memory{base:1,displacement:e.mode_offset},value:0x9fc0}
        && code[5].op==Op::Mxcsr{load:true,memory:Memory{base:1,displacement:e.mode_offset}},"exact exclusive MXCSR save/set setup")?;
    require(code[6].op==Op::Load{register:10,memory:Memory{base:8,displacement:8},wide:true}
        && code[7].op==Op::LoadBits{register:3,memory:Memory{base:8,displacement:20}},"complete block descriptor setup")?;
    let n=code.len();
    require(code[n-5].op==Op::Add{register:10,value:4}
        && code[n-4].op==Op::Decrement(11)
        && code[n-3].op==Op::Branch{equal:false,target:code[8].start}
        && code[n-2].op==Op::Mxcsr{load:true,memory:Memory{base:1,displacement:e.saved_mode_offset}},"exact bounded loop and FP restoration tail")?;
    require(code.iter().filter(|i|matches!(i.op,Op::Branch{..})).count()==2
        && code.iter().filter(|i|matches!(i.op,Op::Mxcsr{..})).count()==3,"extra control/FP paths")?;
    for i in &code[8..n-5] {require(!matches!(i.op,Op::Branch{..}|Op::Return|Op::Mxcsr{..}|Op::Add{..}|Op::Decrement(_)|Op::Test(_)),"unexpected interior control or FP operation")?;}
    Ok(())
}
struct Machine<'a> {
    e:&'a Expected, registers:[u64;16], sse:[u32;6], context:Vec<u32>, parameters:Vec<u32>, output:Vec<u32>,
    cb:u64,pb:u64,ob:u64,bb:u64,frames:usize,fp:u32,initial_fp:u32,completed:usize,
    values:Vec<u32>,value_writes:usize,report_writes:usize,state_writes:usize,fp_events:usize,
    zero_reads:usize, zero_context:Vec<u32>,zf:bool,
}
impl<'a> Machine<'a> {
    fn new(e:&'a Expected,parameters:&[u32],fp:u32,frames:usize,instance:usize,state:&[u32],report:[u32;4])->Self {
        let cb=0x20000+instance as u64*0x100000; let pb=cb+0x20000;let ob=cb+0x40000;let bb=cb+0x60000;
        let mut context=vec![0xa5a5a5a5;e.context_words];context[..state.len()].copy_from_slice(state);
        context[e.report_offset as usize/4..e.report_offset as usize/4+4].copy_from_slice(&report);
        let mut registers=[0xa6b7c8d9eafbedfc;16];registers[1]=cb;registers[2]=pb;registers[8]=bb;
        let values=e.values.iter().map(|v|match *v {Value::State(i)=>state[i],Value::Parameter(i)=>parameters[i],Value::Word(w)=>w}).collect();
        Self{e,registers,sse:[0xbaadf00d;6],zero_context:context.clone(),context,parameters:parameters.to_vec(),output:vec![0xcdcdcdcd;frames+2],
            cb,pb,ob,bb,frames,fp,initial_fp:fp,completed:0,values,value_writes:0,report_writes:0,state_writes:0,fp_events:0,zero_reads:0,zf:false}
    }
    fn address(&self,m:Memory)->Result<u64> {
        self.registers[m.base].checked_add(u64::from(m.displacement)).ok_or_else(||bad("virtual address overflow"))
    }
    fn read(&mut self,address:u64,wide:bool)->Result<u64> {
        require(address&3==0,"unaligned virtual read")?;
        if self.frames==0 {require(address==self.bb+16 && !wide,"zero path reads anything but frames")?;self.zero_reads+=1;}
        if address==self.bb+16 && !wide {return Ok(self.frames as u64);}
        if address==self.bb+8 && wide {return Ok(self.ob);}
        if address==self.bb+20 && !wide {return Ok(0x473b8000);}
        require(!wide,"unexpected wide virtual read")?;
        if address>=self.pb && address<self.pb+self.parameters.len() as u64*4 {return Ok(u64::from(self.parameters[((address-self.pb)/4)as usize]));}
        if address>=self.cb && address<self.cb+self.context.len() as u64*4 {
            let index=((address-self.cb)/4)as usize;
            require(index<(self.e.saved_mode_offset/4)as usize,"body must never reload private report/MXCSR as DAG values")?;
            if index<self.e.state_initial.len() {require(self.state_writes==0,"incoming-state read after deferred commit")?;}
            else {require(index-self.e.state_initial.len()<self.value_writes,"uninitialized or previous-frame scratch read")?;}
            return Ok(u64::from(self.context[index]));
        }
        Err(bad("read outside the exact virtual context/parameters/block fields"))
    }
    fn report(&self)->Result<[u32;4]> {
        let complete=self.values[self.e.complete];require(complete<=1,"noncanonical fixture Bool")?;
        Ok([1|(complete<<1),self.values[self.e.on_token],self.values[self.e.off_token],0])
    }
    fn write(&mut self,address:u64,value:u32)->Result<()> {
        require(self.frames>0 && address&3==0,"zero path store or unaligned virtual store")?;
        if address>=self.cb && address<self.cb+self.context.len() as u64*4 {
            let offset=(address-self.cb)as usize; let index=offset/4;
            if offset==self.e.mode_offset as usize {
                require(self.completed==0 && self.value_writes==0 && self.fp_events==1 && value==0x9fc0,"FP mode storage alias/order/value")?;
            } else if offset>=self.e.report_offset as usize {
                let field=(offset-self.e.report_offset as usize)/4;
                require(field==self.report_writes && field<4 && self.value_writes==self.e.values.len() && self.state_writes==0,"tuple is not a complete ordered precommit overwrite")?;
                require(value==self.report()?[field],"literal captured report word differs")?;self.report_writes+=1;
            } else if index<self.e.state_initial.len() {
                require(self.report_writes==4 && self.state_writes<self.e.writes.len(),"deferred commit precedes complete tuple")?;
                let (slot,root)=self.e.writes[self.state_writes];
                require(index==slot && value==self.values[root],"deferred commit slot/value differs")?;self.state_writes+=1;
            } else {
                require(offset<self.e.saved_mode_offset as usize,"DAG store overlaps exclusive MXCSR storage")?;
                let which=index-self.e.state_initial.len();
                require(which==self.value_writes && which<self.e.values.len() && value==self.values[which] && self.report_writes==0 && self.state_writes==0,"DAG store order/value differs")?;
                require(self.fp==0x9fc0 && self.fp_events==2,"DAG starts outside selected complete FP mode")?;self.value_writes+=1;
            }
            self.context[index]=value;return Ok(());
        }
        if address==self.ob+self.completed as u64*4 && self.completed<self.frames {
            require(self.value_writes==self.e.values.len() && self.report_writes==4 && self.state_writes==self.e.writes.len(),"audio precedes complete tuple/state commits")?;
            require(value==self.values[self.e.output] && value==0,"literal positive-zero audio differs")?;
            self.output[self.completed]=value;self.completed+=1;
            self.value_writes=0;self.report_writes=0;self.state_writes=0;
            self.values=self.e.values.iter().map(|v|match *v{Value::State(i)=>self.context[i],Value::Parameter(i)=>self.parameters[i],Value::Word(w)=>w}).collect();
            return Ok(());
        }
        Err(bad("write outside exact context/output or to a parameter/block/canary"))
    }
    fn mxcsr(&mut self,load:bool,address:u64)->Result<()> {
        require(self.frames>0,"zero path MXCSR access")?;
        if !load {
            require(self.fp_events==0 && address==self.cb+u64::from(self.e.saved_mode_offset) && self.fp==self.initial_fp,"exclusive initial MXCSR save")?;
            self.context[self.e.saved_mode_offset as usize/4]=self.fp;self.fp_events=1;
        } else if address==self.cb+u64::from(self.e.mode_offset) {
            require(self.fp_events==1 && self.completed==0 && self.value_writes==0 && self.context[self.e.mode_offset as usize/4]==0x9fc0,"MXCSR mode load order/word")?;
            self.fp=0x9fc0;self.fp_events=2;
        } else {
            require(address==self.cb+u64::from(self.e.saved_mode_offset) && self.fp_events==2 && self.completed==self.frames,"full exit MXCSR restore")?;
            self.fp=self.context[self.e.saved_mode_offset as usize/4];self.fp_events=3;
        }
        Ok(())
    }
    fn run(mut self,code:&[Instruction],boundaries:&BTreeMap<usize,usize>)->Result<Self> {
        let mut pc=0;let mut steps=0;
        let limit=(code.len()+1).checked_mul(self.frames+2).ok_or_else(||bad("virtual step bound overflow"))?;
        loop {
            steps+=1;require(steps<=limit,"virtual loop exceeds frame/owned-code bound")?;
            let op=code.get(pc).ok_or_else(||bad("virtual fallthrough outside owned code"))?.op;pc+=1;
            match op {
                Op::Load{register,memory,wide}=>{let address=self.address(memory)?;self.registers[register]=self.read(address,wide)?;}
                Op::Store{register,memory}=>{let address=self.address(memory)?;self.write(address,self.registers[register]as u32)?;}
                Op::LoadBits{register,memory}=>{let address=self.address(memory)?;self.sse[register]=self.read(address,false)?as u32;}
                Op::StoreBits{register,memory}=>{let address=self.address(memory)?;self.write(address,self.sse[register])?;}
                Op::Immediate{memory,value}=>{let address=self.address(memory)?;self.write(address,value)?;}
                Op::Mxcsr{load,memory}=>{let address=self.address(memory)?;self.mxcsr(load,address)?;}
                Op::Test(reg)=>{self.zf=self.registers[reg]as u32==0;}
                Op::ShiftEax=>{self.registers[0]=u64::from((self.registers[0]as u32).wrapping_shl(1));self.zf=self.registers[0]==0;}
                Op::OrEax(v)=>{self.registers[0]=u64::from(self.registers[0]as u32|u32::from(v));self.zf=self.registers[0]==0;}
                Op::Add{register,value}=>{self.registers[register]=self.registers[register].wrapping_add(u64::from(value));self.zf=self.registers[register]==0;}
                Op::Decrement(reg)=>{self.registers[reg]=u64::from((self.registers[reg]as u32).wrapping_sub(1));self.zf=self.registers[reg]==0;}
                Op::Branch{equal,target}=>{if self.zf==equal{pc=*boundaries.get(&target).ok_or_else(||bad("branch target not instruction boundary"))?;}}
                Op::Return=>break,
            }
        }
        require(self.completed==self.frames && self.fp==self.initial_fp,"processed count or complete MXCSR restoration differs")?;
        require(self.output[self.frames..]==[0xcdcdcdcd,0xcdcdcdcd],"output canary/suffix changed")?;
        if self.frames==0 {require(self.context==self.zero_context && self.fp_events==0 && self.zero_reads==1 && self.output.iter().all(|v|*v==0xcdcdcdcd),"zero path did not preserve entire context/output/FP")?;}
        else {require(self.fp_events==3 && self.value_writes==0 && self.report_writes==0 && self.state_writes==0,"incomplete final frame or FP events")?;}
        Ok(self)
    }
}
/// Validate complete bytes and interpret an independently specified bounded
/// graph. Expected must originate in Program/Plan plus frozen literal maps,
/// never native encoder offsets or a machine-produced semantic sidecar.
pub fn verify(bytes:&[u8],expected:Expected)->Result<Audit> {
    validate_expected(&expected)?;
    require(!bytes.is_empty() && bytes.len()<=16384,"owned code extent")?;
    let mut d=Decoder{bytes,at:0,immediates:vec![],displacements:vec![],conditions:vec![]};
    let mut code=vec![];while d.at<bytes.len(){code.push(d.instruction()?);}
    require(code.last().is_some_and(|i|i.end==bytes.len()),"complete owned byte consumption")?;
    let boundaries: BTreeMap<usize,usize>=code.iter().enumerate().map(|(i,c)|(c.start,i)).collect();
    for i in &code {if let Op::Branch{target,..}=i.op{require(boundaries.contains_key(&target),"branch into operand bytes")?;}}
    shape(&code,&expected)?;
    let modes=[0x1f80,0x1fbf,0x3fbf,0x7fc0,0xffff];
    let pairs=[[0,0],[0x3f800000,0x40000000],[0x3f800000,0x80000000],[0x40000000,0x7fc12345],[0x7f812345,0xffc54321],[0x80000000,0x7f812345],[1,0x807fffff]];
    let mut interpreted_cases=0;let mut interpreted_frames=0;
    for instance in 0..2 { for mode in modes {
        for frames in [0,1,2,64,4096] {
            Machine::new(&expected,&expected.parameter_initial,mode,frames,instance,&expected.state_initial,[0xa5a5a5a5;4]).run(&code,&boundaries)?;
            interpreted_cases+=1;interpreted_frames+=frames;
        }
        let mut state=expected.state_initial.clone();let mut report=[0xa5a5a5a5;4];
        for pair in pairs {for frames in [0,1,2] {
            let m=Machine::new(&expected,&pair,mode,frames,instance,&state,report).run(&code,&boundaries)?;
            state.copy_from_slice(&m.context[..expected.state_initial.len()]);
            report.copy_from_slice(&m.context[expected.report_offset as usize/4..expected.report_offset as usize/4+4]);
            interpreted_cases+=1;interpreted_frames+=frames;
        }}
        for schedule in [&[1,1,1,1][..],&[0,1,0,2,1][..]] {
            let mut state=expected.state_initial.clone();let mut report=[0xa5a5a5a5;4];
            for &frames in schedule {
                let m=Machine::new(&expected,&pairs[1],mode,frames,instance,&state,report).run(&code,&boundaries)?;
                state.copy_from_slice(&m.context[..expected.state_initial.len()]);
                report.copy_from_slice(&m.context[expected.report_offset as usize/4..expected.report_offset as usize/4+4]);
                interpreted_cases+=1;interpreted_frames+=frames;
            }
        }
    }}
    Ok(Audit{instructions:code.len(),branches:2,interpreted_cases,interpreted_frames,
        instruction_offsets:code.iter().map(|i|i.start).collect(),immediate_offsets:d.immediates,
        memory_displacement_offsets:d.displacements,branch_condition_offsets:d.conditions})
}