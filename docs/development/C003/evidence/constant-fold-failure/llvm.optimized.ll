; ModuleID = '\\?\C:\Users\profe\OneDrive\Desktop\Codex Projects\MusicalQCompiler\artifacts\development-C003\conformance\constant-daz-00000001-llvm3\llvm.ll'
source_filename = "\\\\?\\C:\\Users\\profe\\OneDrive\\Desktop\\Codex Projects\\MusicalQCompiler\\artifacts\\development-C003\\conformance\\constant-daz-00000001-llvm3\\llvm.ll"
target datalayout = "e-m:w-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-pc-windows-msvc19.44.35228"

@_fltused = local_unnamed_addr constant i32 0
@mq_descriptor_v1 = private constant [128 x i8] c"MQC1\80\00\00\00\01\00\00\00\00\00\00\00\05\00\00\00\00\00\00\00\00\00\00\00\00\10\00\00\00\04\00\00\C0\9F\00\00\00\00\00\00\01\00\00\00\01\00\00\00@\00\00\00\00\00\00\00\00\00\00\00\01\00\00\00\00\00\00\00\03\00\00\00\00\00\00\00\00\00\00\00\00\00\00\00\02\00\00\00\00\00\00\00\01\00\00\00\00\00\00\00\00\00\00\00\00\00\80?\00\00\00\00\08\00\00\00\00\00\00\00\01\00\00\00", align 8

; Function Attrs: mustprogress nocallback nofree nosync nounwind strictfp willreturn memory(inaccessiblemem: readwrite)
declare float @llvm.experimental.constrained.fmul.f32(float, float, metadata, metadata) #0

; Function Attrs: nounwind strictfp uwtable
define float @mq_tick_v1(ptr %context, ptr readnone captures(none) %parameters, float %input, float %sample_rate) local_unnamed_addr #1 {
entry:
  %fpsaved = getelementptr i8, ptr %context, i64 12
  %fpmode = getelementptr i8, ptr %context, i64 16
  tail call void asm sideeffect "stmxcsr $0", "=*m,~{memory}"(ptr elementtype(i32) %fpsaved) #4
  store volatile i32 40896, ptr %fpmode, align 4
  tail call void asm sideeffect "ldmxcsr $0", "*m,~{memory}"(ptr nonnull elementtype(i32) %fpmode) #4
  %v0 = tail call float asm sideeffect "", "=x,0,~{memory}"(float 0x36A0000000000000) #4
  store volatile float %v0, ptr %context, align 4
  %out1 = getelementptr i8, ptr %context, i64 4
  %v1 = tail call float asm sideeffect "", "=x,0,~{memory}"(float 1.000000e+00) #4
  store volatile float %v1, ptr %out1, align 4
  %out2 = getelementptr i8, ptr %context, i64 8
  %a2 = load volatile float, ptr %context, align 4
  %b2 = load volatile float, ptr %out1, align 4
  %v2 = tail call float @llvm.experimental.constrained.fmul.f32(float %a2, float %b2, metadata !"round.dynamic", metadata !"fpexcept.strict") #5
  store volatile float %v2, ptr %out2, align 4
  %result = load volatile float, ptr %out2, align 4
  tail call void asm sideeffect "ldmxcsr $0", "*m,~{memory}"(ptr elementtype(i32) %fpsaved) #4
  ret float %result
}

; Function Attrs: nounwind strictfp uwtable
define void @mq_process_v1(ptr %context, ptr readnone captures(none) %parameters, ptr readonly captures(none) %block) local_unnamed_addr #1 {
entry:
  %frames_ptr = getelementptr i8, ptr %block, i64 16
  %frames32 = load i32, ptr %frames_ptr, align 4
  %frames32.fr = freeze i32 %frames32
  %empty = icmp eq i32 %frames32.fr, 0
  br i1 %empty, label %done, label %setup

setup:                                            ; preds = %entry
  %frames = zext i32 %frames32.fr to i64
  %output_field = getelementptr i8, ptr %block, i64 8
  %output_ptr = load ptr, ptr %output_field, align 8
  %fpsaved = getelementptr i8, ptr %context, i64 12
  %fpmode = getelementptr i8, ptr %context, i64 16
  tail call void asm sideeffect "stmxcsr $0", "=*m,~{memory}"(ptr elementtype(i32) %fpsaved) #4
  store volatile i32 40896, ptr %fpmode, align 4
  tail call void asm sideeffect "ldmxcsr $0", "*m,~{memory}"(ptr nonnull elementtype(i32) %fpmode) #4
  %xtraiter = and i64 %frames, 7
  %0 = icmp ult i32 %frames32.fr, 8
  br i1 %0, label %loop.epil.preheader, label %setup.new

setup.new:                                        ; preds = %setup
  %unroll_iter = and i64 %frames, 4294967288
  br label %loop

loop:                                             ; preds = %loop, %setup.new
  %frame = phi i64 [ 0, %setup.new ], [ %next.7, %loop ]
  %niter = phi i64 [ 0, %setup.new ], [ %niter.next.7, %loop ]
  %destination = getelementptr float, ptr %output_ptr, i64 %frame
  store volatile float 0x36A0000000000000, ptr %destination, align 4
  %1 = getelementptr float, ptr %output_ptr, i64 %frame
  %destination.1 = getelementptr i8, ptr %1, i64 4
  store volatile float 0x36A0000000000000, ptr %destination.1, align 4
  %2 = getelementptr float, ptr %output_ptr, i64 %frame
  %destination.2 = getelementptr i8, ptr %2, i64 8
  store volatile float 0x36A0000000000000, ptr %destination.2, align 4
  %3 = getelementptr float, ptr %output_ptr, i64 %frame
  %destination.3 = getelementptr i8, ptr %3, i64 12
  store volatile float 0x36A0000000000000, ptr %destination.3, align 4
  %4 = getelementptr float, ptr %output_ptr, i64 %frame
  %destination.4 = getelementptr i8, ptr %4, i64 16
  store volatile float 0x36A0000000000000, ptr %destination.4, align 4
  %5 = getelementptr float, ptr %output_ptr, i64 %frame
  %destination.5 = getelementptr i8, ptr %5, i64 20
  store volatile float 0x36A0000000000000, ptr %destination.5, align 4
  %6 = getelementptr float, ptr %output_ptr, i64 %frame
  %destination.6 = getelementptr i8, ptr %6, i64 24
  store volatile float 0x36A0000000000000, ptr %destination.6, align 4
  %7 = getelementptr float, ptr %output_ptr, i64 %frame
  %destination.7 = getelementptr i8, ptr %7, i64 28
  store volatile float 0x36A0000000000000, ptr %destination.7, align 4
  %next.7 = add nuw nsw i64 %frame, 8
  %niter.next.7 = add i64 %niter, 8
  %niter.ncmp.7 = icmp eq i64 %niter.next.7, %unroll_iter
  br i1 %niter.ncmp.7, label %restore.unr-lcssa, label %loop

restore.unr-lcssa:                                ; preds = %loop
  %lcmp.mod.not = icmp eq i64 %xtraiter, 0
  br i1 %lcmp.mod.not, label %restore, label %loop.epil.preheader

loop.epil.preheader:                              ; preds = %restore.unr-lcssa, %setup
  %frame.epil.init = phi i64 [ 0, %setup ], [ %next.7, %restore.unr-lcssa ]
  %lcmp.mod1 = icmp ne i64 %xtraiter, 0
  tail call void @llvm.assume(i1 %lcmp.mod1)
  br label %loop.epil

loop.epil:                                        ; preds = %loop.epil, %loop.epil.preheader
  %frame.epil = phi i64 [ %frame.epil.init, %loop.epil.preheader ], [ %next.epil, %loop.epil ]
  %epil.iter = phi i64 [ 0, %loop.epil.preheader ], [ %epil.iter.next, %loop.epil ]
  %destination.epil = getelementptr float, ptr %output_ptr, i64 %frame.epil
  store volatile float 0x36A0000000000000, ptr %destination.epil, align 4
  %next.epil = add nuw nsw i64 %frame.epil, 1
  %epil.iter.next = add i64 %epil.iter, 1
  %epil.iter.cmp.not = icmp eq i64 %epil.iter.next, %xtraiter
  br i1 %epil.iter.cmp.not, label %restore, label %loop.epil, !llvm.loop !0

restore:                                          ; preds = %loop.epil, %restore.unr-lcssa
  tail call void asm sideeffect "ldmxcsr $0", "*m,~{memory}"(ptr elementtype(i32) %fpsaved) #4
  br label %done

done:                                             ; preds = %restore, %entry
  ret void
}

; Function Attrs: mustprogress nofree norecurse nosync nounwind willreturn memory(none)
define noundef nonnull ptr @mq_query_v1() local_unnamed_addr #2 {
entry:
  ret ptr @mq_descriptor_v1
}

; Function Attrs: nocallback nofree nosync nounwind willreturn memory(inaccessiblemem: write)
declare void @llvm.assume(i1 noundef) #3

attributes #0 = { mustprogress nocallback nofree nosync nounwind strictfp willreturn memory(inaccessiblemem: readwrite) }
attributes #1 = { nounwind strictfp uwtable "denormal-fp-math"="dynamic,dynamic" }
attributes #2 = { mustprogress nofree norecurse nosync nounwind willreturn memory(none) }
attributes #3 = { nocallback nofree nosync nounwind willreturn memory(inaccessiblemem: write) }
attributes #4 = { nounwind strictfp }
attributes #5 = { strictfp }

!0 = distinct !{!0, !1}
!1 = !{!"llvm.loop.unroll.disable"}
