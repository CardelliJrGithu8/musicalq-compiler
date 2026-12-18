target triple = "x86_64-pc-windows-msvc"

@_fltused = constant i32 0

declare float @llvm.experimental.constrained.fadd.f32(float, float, metadata, metadata) strictfp
declare float @llvm.experimental.constrained.fsub.f32(float, float, metadata, metadata) strictfp
declare float @llvm.experimental.constrained.fmul.f32(float, float, metadata, metadata) strictfp
declare float @llvm.experimental.constrained.fdiv.f32(float, float, metadata, metadata) strictfp
define float @mq_tick_v1(ptr %context, ptr %parameters, float %input, float %sample_rate) strictfp nounwind uwtable "denormal-fp-math"="dynamic,dynamic" {
entry:
  %fpsaved = getelementptr i8, ptr %context, i64 12
  %fpmode = getelementptr i8, ptr %context, i64 16
  call void asm sideeffect "stmxcsr $0", "=*m,~{memory}"(ptr elementtype(i32) %fpsaved) strictfp
  store volatile i32 40896, ptr %fpmode, align 4
  call void asm sideeffect "ldmxcsr $0", "*m,~{memory}"(ptr elementtype(i32) %fpmode) strictfp
  %out0 = getelementptr i8, ptr %context, i64 0
  %literal0 = bitcast i32 1 to float
  %v0 = call float asm sideeffect "", "=x,0,~{memory}"(float %literal0) strictfp
  store volatile float %v0, ptr %out0, align 4
  %out1 = getelementptr i8, ptr %context, i64 4
  %literal1 = bitcast i32 1065353216 to float
  %v1 = call float asm sideeffect "", "=x,0,~{memory}"(float %literal1) strictfp
  store volatile float %v1, ptr %out1, align 4
  %out2 = getelementptr i8, ptr %context, i64 8
  %a_ptr2 = getelementptr i8, ptr %context, i64 0
  %a2 = load volatile float, ptr %a_ptr2, align 4
  %b_ptr2 = getelementptr i8, ptr %context, i64 4
  %b2 = load volatile float, ptr %b_ptr2, align 4
  %v2 = call float @llvm.experimental.constrained.fmul.f32(float %a2, float %b2, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  store volatile float %v2, ptr %out2, align 4
  %result_ptr = getelementptr i8, ptr %context, i64 8
  %result = load volatile float, ptr %result_ptr, align 4
  call void asm sideeffect "ldmxcsr $0", "*m,~{memory}"(ptr elementtype(i32) %fpsaved) strictfp
  ret float %result
}

define void @mq_process_v1(ptr %context, ptr %parameters, ptr %block) strictfp nounwind uwtable "denormal-fp-math"="dynamic,dynamic" {
entry:
  %frames_ptr = getelementptr i8, ptr %block, i64 16
  %frames32 = load i32, ptr %frames_ptr, align 4
  %empty = icmp eq i32 %frames32, 0
  br i1 %empty, label %done, label %setup
setup:
  %frames = zext i32 %frames32 to i64
  %output_field = getelementptr i8, ptr %block, i64 8
  %output_ptr = load ptr, ptr %output_field, align 8
  %rate_ptr = getelementptr i8, ptr %block, i64 20
  %rate = load float, ptr %rate_ptr, align 4
  %fpsaved = getelementptr i8, ptr %context, i64 12
  %fpmode = getelementptr i8, ptr %context, i64 16
  call void asm sideeffect "stmxcsr $0", "=*m,~{memory}"(ptr elementtype(i32) %fpsaved) strictfp
  store volatile i32 40896, ptr %fpmode, align 4
  call void asm sideeffect "ldmxcsr $0", "*m,~{memory}"(ptr elementtype(i32) %fpmode) strictfp
  br label %loop
loop:
  %frame = phi i64 [ 0, %setup ], [ %next, %loop ]
  %v0 = bitcast i32 1 to float
  %v1 = bitcast i32 1065353216 to float
  %v2 = call float @llvm.experimental.constrained.fmul.f32(float %v0, float %v1, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  %destination = getelementptr float, ptr %output_ptr, i64 %frame
  store volatile float %v2, ptr %destination, align 4
  %next = add nuw i64 %frame, 1
  %more = icmp ult i64 %next, %frames
  br i1 %more, label %loop, label %restore
restore:
  call void asm sideeffect "ldmxcsr $0", "*m,~{memory}"(ptr elementtype(i32) %fpsaved) strictfp
  br label %done
done:
  ret void
}

@mq_descriptor_v1 = private constant [128 x i8] c"\4D\51\43\31\80\00\00\00\01\00\00\00\00\00\00\00\05\00\00\00\00\00\00\00\00\00\00\00\00\10\00\00\00\04\00\00\C0\9F\00\00\00\00\00\00\01\00\00\00\01\00\00\00\40\00\00\00\00\00\00\00\00\00\00\00\01\00\00\00\00\00\00\00\03\00\00\00\00\00\00\00\00\00\00\00\00\00\00\00\02\00\00\00\00\00\00\00\01\00\00\00\00\00\00\00\00\00\00\00\00\00\80\3F\00\00\00\00\08\00\00\00\00\00\00\00\01\00\00\00", align 8
define ptr @mq_query_v1() nounwind {
entry:
  ret ptr @mq_descriptor_v1
}
