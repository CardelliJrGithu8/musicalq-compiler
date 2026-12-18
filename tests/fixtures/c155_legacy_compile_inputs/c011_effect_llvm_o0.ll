target triple = "x86_64-pc-windows-msvc"

@_fltused = constant i32 0

declare float @llvm.experimental.constrained.fadd.f32(float, float, metadata, metadata) strictfp
declare float @llvm.experimental.constrained.fsub.f32(float, float, metadata, metadata) strictfp
declare float @llvm.experimental.constrained.fmul.f32(float, float, metadata, metadata) strictfp
declare float @llvm.experimental.constrained.fdiv.f32(float, float, metadata, metadata) strictfp
define internal void @mq_public_body_v1(ptr %context, ptr %parameters, ptr %block) alwaysinline strictfp nounwind uwtable "denormal-fp-math"="dynamic,dynamic" {
entry:
  %frames_ptr = getelementptr i8, ptr %block, i64 16
  %frames32 = load i32, ptr %frames_ptr, align 4
  %empty = icmp eq i32 %frames32, 0
  br i1 %empty, label %done, label %setup
setup:
  %frames = zext i32 %frames32 to i64
  %input_ptr = load ptr, ptr %block, align 8
  %output_field = getelementptr i8, ptr %block, i64 8
  %output_ptr = load ptr, ptr %output_field, align 8
  %rate_ptr = getelementptr i8, ptr %block, i64 20
  %rate = load float, ptr %rate_ptr, align 4
  %fpsaved = getelementptr i8, ptr %context, i64 36
  %fpmode = getelementptr i8, ptr %context, i64 40
  call void asm sideeffect "stmxcsr $0", "=*m,~{memory}"(ptr elementtype(i32) %fpsaved) strictfp
  store volatile i32 40896, ptr %fpmode, align 4
  call void asm sideeffect "ldmxcsr $0", "*m,~{memory}"(ptr elementtype(i32) %fpmode) strictfp
  %literal5 = bitcast i32 1056964608 to float
  %v5 = call float asm sideeffect "", "=x,0,~{memory}"(float %literal5) strictfp
  br label %loop
loop:
  %frame = phi i64 [ 0, %setup ], [ %next, %loop ]
  %sample_ptr = getelementptr float, ptr %input_ptr, i64 %frame
  %sample = load volatile float, ptr %sample_ptr, align 4
  %ptr1 = getelementptr i8, ptr %parameters, i64 0
  %v1 = load volatile float, ptr %ptr1, align 4
  %ptr2 = getelementptr i8, ptr %context, i64 0
  %v2 = load volatile float, ptr %ptr2, align 4
  %v3 = call float @llvm.experimental.constrained.fmul.f32(float %sample, float %v1, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  %v4 = call float @llvm.experimental.constrained.fadd.f32(float %v3, float %v2, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  %v6 = call float @llvm.experimental.constrained.fmul.f32(float %v2, float %v5, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  %v7 = call float @llvm.experimental.constrained.fadd.f32(float %v6, float %v3, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  %commit_dst0 = getelementptr i8, ptr %context, i64 0
  store volatile float %v7, ptr %commit_dst0, align 4
  %destination = getelementptr float, ptr %output_ptr, i64 %frame
  store volatile float %v4, ptr %destination, align 4
  %next = add nuw i64 %frame, 1
  %more = icmp ult i64 %next, %frames
  br i1 %more, label %loop, label %restore
restore:
  call void asm sideeffect "ldmxcsr $0", "*m,~{memory}"(ptr elementtype(i32) %fpsaved) strictfp
  br label %done
done:
  ret void
}

define i32 @aud_query(ptr %out, i32 %bytes) nounwind uwtable {
entry:
  %queryaddr = ptrtoint ptr %out to i64
  %queryalign = and i64 %queryaddr, 3
  %queryaligned = icmp eq i64 %queryalign, 0
  %querylow = icmp uge i64 %queryaddr, 65536
  %queryend = add i64 %queryaddr, 48
  %queryhigh = icmp ule i64 %queryend, 140737488355328
  %querynooverflow = icmp uge i64 %queryend, %queryaddr
  %querya = and i1 %queryaligned, %querylow
  %queryb = and i1 %queryhigh, %querynooverflow
  %queryok = and i1 %querya, %queryb
  %enough = icmp uge i32 %bytes, 48
  %ok = and i1 %queryok, %enough
  br i1 %ok, label %write, label %invalid
invalid:
  ret i32 1
write:
  %q0 = getelementptr i32, ptr %out, i64 0
  store i32 1, ptr %q0, align 4
  %q1 = getelementptr i32, ptr %out, i64 1
  store i32 48, ptr %q1, align 4
  %q2 = getelementptr i32, ptr %out, i64 2
  store i32 24, ptr %q2, align 4
  %q3 = getelementptr i32, ptr %out, i64 3
  store i32 4, ptr %q3, align 4
  %q4 = getelementptr i32, ptr %out, i64 4
  store i32 1, ptr %q4, align 4
  %q5 = getelementptr i32, ptr %out, i64 5
  store i32 1, ptr %q5, align 4
  %q6 = getelementptr i32, ptr %out, i64 6
  store i32 1, ptr %q6, align 4
  %q7 = getelementptr i32, ptr %out, i64 7
  store i32 4096, ptr %q7, align 4
  %q8 = getelementptr i32, ptr %out, i64 8
  store i32 0, ptr %q8, align 4
  %q9 = getelementptr i32, ptr %out, i64 9
  store i32 0, ptr %q9, align 4
  %q10 = getelementptr i32, ptr %out, i64 10
  store i32 8000, ptr %q10, align 4
  %q11 = getelementptr i32, ptr %out, i64 11
  store i32 192000, ptr %q11, align 4
  ret i32 0
}

define i32 @aud_prepare(ptr %state, i32 %bytes, float %rate, i32 %capacity) nounwind uwtable {
entry:
  %stateaddr = ptrtoint ptr %state to i64
  %statealign = and i64 %stateaddr, 3
  %statealigned = icmp eq i64 %statealign, 0
  %statelow = icmp uge i64 %stateaddr, 65536
  %stateend = add i64 %stateaddr, 24
  %statehigh = icmp ule i64 %stateend, 140737488355328
  %statenooverflow = icmp uge i64 %stateend, %stateaddr
  %statea = and i1 %statealigned, %statelow
  %stateb = and i1 %statehigh, %statenooverflow
  %stateok = and i1 %statea, %stateb
  %enough = icmp uge i32 %bytes, 24
  %caplow = icmp uge i32 %capacity, 1
  %caphigh = icmp ule i32 %capacity, 4096
  %ratebits = bitcast float %rate to i32
  %ratelow = icmp uge i32 %ratebits, 1174011904
  %ratehigh = icmp ule i32 %ratebits, 1211858944
  %a = and i1 %stateok, %enough
  %b = and i1 %caplow, %caphigh
  %c = and i1 %ratelow, %ratehigh
  %d = and i1 %a, %b
  %ok = and i1 %c, %d
  br i1 %ok, label %write, label %invalid
invalid:
  ret i32 1
write:
  store i32 1096107009, ptr %state, align 4
  %cap = getelementptr i32, ptr %state, i64 1
  store i32 %capacity, ptr %cap, align 4
  %rateptr = getelementptr i32, ptr %state, i64 2
  store i32 %ratebits, ptr %rateptr, align 4
  %tag = getelementptr i32, ptr %state, i64 3
  store i32 6623332, ptr %tag, align 4
  %s0 = getelementptr i32, ptr %state, i64 4
  store i32 2147483648, ptr %s0, align 4
  %p0 = getelementptr i32, ptr %state, i64 5
  store i32 1056964608, ptr %p0, align 4
  ret i32 0
}

define i32 @aud_reset(ptr %state) nounwind uwtable {
entry:
  %stateaddr = ptrtoint ptr %state to i64
  %statealign = and i64 %stateaddr, 3
  %statealigned = icmp eq i64 %statealign, 0
  %statelow = icmp uge i64 %stateaddr, 65536
  %stateend = add i64 %stateaddr, 24
  %statehigh = icmp ule i64 %stateend, 140737488355328
  %statenooverflow = icmp uge i64 %stateend, %stateaddr
  %statea = and i1 %statealigned, %statelow
  %stateb = and i1 %statehigh, %statenooverflow
  %stateok = and i1 %statea, %stateb
  br i1 %stateok, label %header, label %invalid
invalid:
  ret i32 1
header:
  %magic = load i32, ptr %state, align 4
  %tagptr = getelementptr i32, ptr %state, i64 3
  %tag = load i32, ptr %tagptr, align 4
  %magiceq = icmp eq i32 %magic, 1096107009
  %tageq = icmp eq i32 %tag, 6623332
  %headercap = getelementptr i32, ptr %state, i64 1
  %hc = load i32, ptr %headercap, align 4
  %hclow = icmp uge i32 %hc, 1
  %hchigh = icmp ule i32 %hc, 4096
  %headerrate = getelementptr i32, ptr %state, i64 2
  %hr = load i32, ptr %headerrate, align 4
  %hrlow = icmp uge i32 %hr, 1174011904
  %hrhigh = icmp ule i32 %hr, 1211858944
  %ha = and i1 %magiceq, %tageq
  %hb = and i1 %hclow, %hchigh
  %hd = and i1 %hrlow, %hrhigh
  %he = and i1 %ha, %hb
  %prepared = and i1 %he, %hd
  br i1 %prepared, label %ready, label %invalid
ready:
  %s0 = getelementptr i32, ptr %state, i64 4
  store i32 2147483648, ptr %s0, align 4
  ret i32 0
}

define i32 @aud_release(ptr %state) nounwind uwtable {
entry:
  %stateaddr = ptrtoint ptr %state to i64
  %statealign = and i64 %stateaddr, 3
  %statealigned = icmp eq i64 %statealign, 0
  %statelow = icmp uge i64 %stateaddr, 65536
  %stateend = add i64 %stateaddr, 24
  %statehigh = icmp ule i64 %stateend, 140737488355328
  %statenooverflow = icmp uge i64 %stateend, %stateaddr
  %statea = and i1 %statealigned, %statelow
  %stateb = and i1 %statehigh, %statenooverflow
  %stateok = and i1 %statea, %stateb
  br i1 %stateok, label %header, label %invalid
invalid:
  ret i32 1
header:
  %magic = load i32, ptr %state, align 4
  %tagptr = getelementptr i32, ptr %state, i64 3
  %tag = load i32, ptr %tagptr, align 4
  %magiceq = icmp eq i32 %magic, 1096107009
  %tageq = icmp eq i32 %tag, 6623332
  %headercap = getelementptr i32, ptr %state, i64 1
  %hc = load i32, ptr %headercap, align 4
  %hclow = icmp uge i32 %hc, 1
  %hchigh = icmp ule i32 %hc, 4096
  %headerrate = getelementptr i32, ptr %state, i64 2
  %hr = load i32, ptr %headerrate, align 4
  %hrlow = icmp uge i32 %hr, 1174011904
  %hrhigh = icmp ule i32 %hr, 1211858944
  %ha = and i1 %magiceq, %tageq
  %hb = and i1 %hclow, %hchigh
  %hd = and i1 %hrlow, %hrhigh
  %he = and i1 %ha, %hb
  %prepared = and i1 %he, %hd
  br i1 %prepared, label %ready, label %invalid
ready:
  store i32 0, ptr %state, align 4
  ret i32 0
}

define i32 @aud_set_param(ptr %state, i32 %index, float %value) nounwind uwtable {
entry:
  %stateaddr = ptrtoint ptr %state to i64
  %statealign = and i64 %stateaddr, 3
  %statealigned = icmp eq i64 %statealign, 0
  %statelow = icmp uge i64 %stateaddr, 65536
  %stateend = add i64 %stateaddr, 24
  %statehigh = icmp ule i64 %stateend, 140737488355328
  %statenooverflow = icmp uge i64 %stateend, %stateaddr
  %statea = and i1 %statealigned, %statelow
  %stateb = and i1 %statehigh, %statenooverflow
  %stateok = and i1 %statea, %stateb
  br i1 %stateok, label %header, label %invalid
invalid:
  ret i32 1
header:
  %magic = load i32, ptr %state, align 4
  %tagptr = getelementptr i32, ptr %state, i64 3
  %tag = load i32, ptr %tagptr, align 4
  %magiceq = icmp eq i32 %magic, 1096107009
  %tageq = icmp eq i32 %tag, 6623332
  %headercap = getelementptr i32, ptr %state, i64 1
  %hc = load i32, ptr %headercap, align 4
  %hclow = icmp uge i32 %hc, 1
  %hchigh = icmp ule i32 %hc, 4096
  %headerrate = getelementptr i32, ptr %state, i64 2
  %hr = load i32, ptr %headerrate, align 4
  %hrlow = icmp uge i32 %hr, 1174011904
  %hrhigh = icmp ule i32 %hr, 1211858944
  %ha = and i1 %magiceq, %tageq
  %hb = and i1 %hclow, %hchigh
  %hd = and i1 %hrlow, %hrhigh
  %he = and i1 %ha, %hb
  %prepared = and i1 %he, %hd
  br i1 %prepared, label %ready, label %invalid
ready:
  %indexok = icmp ult i32 %index, 1
  br i1 %indexok, label %write, label %badindex
badindex:
  ret i32 2
write:
  %index64 = zext i32 %index to i64
  %params = getelementptr i8, ptr %state, i64 20
  %destination = getelementptr i32, ptr %params, i64 %index64
  %bits = bitcast float %value to i32
  store i32 %bits, ptr %destination, align 4
  ret i32 0
}

define i32 @aud_process(ptr %state, ptr %input, ptr %output, i32 %frames) strictfp nounwind uwtable "denormal-fp-math"="dynamic,dynamic" {
entry:
  %context = alloca [11 x i32], align 16
  %block = alloca [24 x i8], align 8
  %stateaddr = ptrtoint ptr %state to i64
  %statealign = and i64 %stateaddr, 3
  %statealigned = icmp eq i64 %statealign, 0
  %statelow = icmp uge i64 %stateaddr, 65536
  %stateend = add i64 %stateaddr, 24
  %statehigh = icmp ule i64 %stateend, 140737488355328
  %statenooverflow = icmp uge i64 %stateend, %stateaddr
  %statea = and i1 %statealigned, %statelow
  %stateb = and i1 %statehigh, %statenooverflow
  %stateok = and i1 %statea, %stateb
  br i1 %stateok, label %header, label %invalid
invalid:
  ret i32 1
header:
  %magic = load i32, ptr %state, align 4
  %tagptr = getelementptr i32, ptr %state, i64 3
  %tag = load i32, ptr %tagptr, align 4
  %magiceq = icmp eq i32 %magic, 1096107009
  %tageq = icmp eq i32 %tag, 6623332
  %headercap = getelementptr i32, ptr %state, i64 1
  %hc = load i32, ptr %headercap, align 4
  %hclow = icmp uge i32 %hc, 1
  %hchigh = icmp ule i32 %hc, 4096
  %headerrate = getelementptr i32, ptr %state, i64 2
  %hr = load i32, ptr %headerrate, align 4
  %hrlow = icmp uge i32 %hr, 1174011904
  %hrhigh = icmp ule i32 %hr, 1211858944
  %ha = and i1 %magiceq, %tageq
  %hb = and i1 %hclow, %hchigh
  %hd = and i1 %hrlow, %hrhigh
  %he = and i1 %ha, %hb
  %prepared = and i1 %he, %hd
  br i1 %prepared, label %ready, label %invalid
ready:
  %capptr = getelementptr i32, ptr %state, i64 1
  %capacity = load i32, ptr %capptr, align 4
  %caplow = icmp uge i32 %capacity, 1
  %caphigh = icmp ule i32 %capacity, 4096
  %within = icmp ule i32 %frames, %capacity
  %ca = and i1 %caplow, %caphigh
  %framesok = and i1 %ca, %within
  br i1 %framesok, label %nonempty, label %badframes
badframes:
  ret i32 2
nonempty:
  %empty = icmp eq i32 %frames, 0
  br i1 %empty, label %done, label %buffers
buffers:
  %frames64 = zext i32 %frames to i64
  %extent = mul i64 %frames64, 4
  %outputaddr = ptrtoint ptr %output to i64
  %outputalign = and i64 %outputaddr, 3
  %outputaligned = icmp eq i64 %outputalign, 0
  %outputlow = icmp uge i64 %outputaddr, 65536
  %outputend = add i64 %outputaddr, 4
  %outputhigh = icmp ule i64 %outputend, 140737488355328
  %outputnooverflow = icmp uge i64 %outputend, %outputaddr
  %outputa = and i1 %outputaligned, %outputlow
  %outputb = and i1 %outputhigh, %outputnooverflow
  %outputok = and i1 %outputa, %outputb
  %outend = add i64 %outputaddr, %extent
  %outnooverflow = icmp uge i64 %outend, %outputaddr
  %outuser = icmp ule i64 %outend, 140737488355328
  %outbefore = icmp ule i64 %outend, %stateaddr
  %outafter = icmp uge i64 %outputaddr, %stateend
  %outdisjoint = or i1 %outbefore, %outafter
  %oa = and i1 %outputok, %outnooverflow
  %ob = and i1 %outuser, %outdisjoint
  %outok = and i1 %oa, %ob
  %inputaddr = ptrtoint ptr %input to i64
  %inputalign = and i64 %inputaddr, 3
  %inputaligned = icmp eq i64 %inputalign, 0
  %inputlow = icmp uge i64 %inputaddr, 65536
  %inputend = add i64 %inputaddr, 4
  %inputhigh = icmp ule i64 %inputend, 140737488355328
  %inputnooverflow = icmp uge i64 %inputend, %inputaddr
  %inputa = and i1 %inputaligned, %inputlow
  %inputb = and i1 %inputhigh, %inputnooverflow
  %inputok = and i1 %inputa, %inputb
  %inend = add i64 %inputaddr, %extent
  %innooverflow = icmp uge i64 %inend, %inputaddr
  %inuser = icmp ule i64 %inend, 140737488355328
  %inbefore = icmp ule i64 %inend, %stateaddr
  %inafter = icmp uge i64 %inputaddr, %stateend
  %indisjoint = or i1 %inbefore, %inafter
  %ia = and i1 %inputok, %innooverflow
  %ib = and i1 %inuser, %indisjoint
  %inok = and i1 %ia, %ib
  %exactalias = icmp eq i64 %inputaddr, %outputaddr
  %ibeforeo = icmp ule i64 %inend, %outputaddr
  %obeforei = icmp ule i64 %outend, %inputaddr
  %separate = or i1 %ibeforeo, %obeforei
  %aliasok = or i1 %exactalias, %separate
  %both = and i1 %inok, %outok
  %buffersok = and i1 %both, %aliasok
  br i1 %buffersok, label %execute, label %badbuffers
badbuffers:
  ret i32 3
execute:
  %pub0 = getelementptr i32, ptr %state, i64 4
  %old0 = load i32, ptr %pub0, align 4
  %ctx0 = getelementptr i32, ptr %context, i64 0
  store i32 %old0, ptr %ctx0, align 4
  %params = getelementptr i8, ptr %state, i64 20
  store ptr %input, ptr %block, align 8
  %outfield = getelementptr i8, ptr %block, i64 8
  store ptr %output, ptr %outfield, align 8
  %framesfield = getelementptr i8, ptr %block, i64 16
  store i32 %frames, ptr %framesfield, align 4
  %rateptr = getelementptr i32, ptr %state, i64 2
  %ratebits = load i32, ptr %rateptr, align 4
  %ratefield = getelementptr i8, ptr %block, i64 20
  store i32 %ratebits, ptr %ratefield, align 4
  call void @mq_public_body_v1(ptr %context, ptr %params, ptr %block) strictfp
  %next0 = load i32, ptr %ctx0, align 4
  store i32 %next0, ptr %pub0, align 4
  br label %done
done:
  ret i32 0
}
