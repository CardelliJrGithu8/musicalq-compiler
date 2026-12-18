target triple = "x86_64-pc-windows-msvc"

@_fltused = constant i32 0

declare float @llvm.experimental.constrained.fadd.f32(float, float, metadata, metadata) strictfp
declare float @llvm.experimental.constrained.fsub.f32(float, float, metadata, metadata) strictfp
declare float @llvm.experimental.constrained.fmul.f32(float, float, metadata, metadata) strictfp
declare float @llvm.experimental.constrained.fdiv.f32(float, float, metadata, metadata) strictfp
declare i1 @llvm.experimental.constrained.fcmp.f32(float, float, metadata, metadata) strictfp
define float @mq_tick_v1(ptr %context, ptr %parameters, float %input, float %sample_rate) strictfp nounwind uwtable "denormal-fp-math"="dynamic,dynamic" {
entry:
  %fpsaved = getelementptr i8, ptr %context, i64 1316
  %fpmode = getelementptr i8, ptr %context, i64 1320
  call void asm sideeffect "stmxcsr $0", "=*m,~{memory}"(ptr elementtype(i32) %fpsaved) strictfp
  store volatile i32 40896, ptr %fpmode, align 4
  call void asm sideeffect "ldmxcsr $0", "*m,~{memory}"(ptr elementtype(i32) %fpmode) strictfp
  %out0 = getelementptr i8, ptr %context, i64 64
  %literal0 = bitcast i32 0 to float
  %v0 = call float asm sideeffect "", "=x,0,~{memory}"(float %literal0) strictfp
  store volatile float %v0, ptr %out0, align 4
  %out1 = getelementptr i8, ptr %context, i64 68
  %ptr1 = getelementptr i8, ptr %parameters, i64 0
  %v1 = load volatile float, ptr %ptr1, align 4
  store volatile float %v1, ptr %out1, align 4
  %out2 = getelementptr i8, ptr %context, i64 72
  %ptr2 = getelementptr i8, ptr %parameters, i64 4
  %v2 = load volatile float, ptr %ptr2, align 4
  store volatile float %v2, ptr %out2, align 4
  %out3 = getelementptr i8, ptr %context, i64 76
  %ptr3 = getelementptr i8, ptr %parameters, i64 8
  %v3 = load volatile float, ptr %ptr3, align 4
  store volatile float %v3, ptr %out3, align 4
  %out4 = getelementptr i8, ptr %context, i64 80
  %ptr4 = getelementptr i8, ptr %parameters, i64 12
  %v4 = load volatile float, ptr %ptr4, align 4
  store volatile float %v4, ptr %out4, align 4
  %out5 = getelementptr i8, ptr %context, i64 84
  %ptr5 = getelementptr i8, ptr %parameters, i64 64
  %v5 = load volatile float, ptr %ptr5, align 4
  store volatile float %v5, ptr %out5, align 4
  %out6 = getelementptr i8, ptr %context, i64 88
  %ptr6 = getelementptr i8, ptr %context, i64 0
  %v6 = load volatile float, ptr %ptr6, align 4
  store volatile float %v6, ptr %out6, align 4
  %out7 = getelementptr i8, ptr %context, i64 92
  %ptr7 = getelementptr i8, ptr %context, i64 4
  %v7 = load volatile i32, ptr %ptr7, align 4
  store volatile i32 %v7, ptr %out7, align 4
  %out8 = getelementptr i8, ptr %context, i64 96
  %ptr8 = getelementptr i8, ptr %context, i64 8
  %v8 = load volatile float, ptr %ptr8, align 4
  store volatile float %v8, ptr %out8, align 4
  %out9 = getelementptr i8, ptr %context, i64 100
  %ptr9 = getelementptr i8, ptr %context, i64 12
  %state_word9 = load volatile i32, ptr %ptr9, align 4
  %v9 = icmp ne i32 %state_word9, 0
  %word9 = zext i1 %v9 to i32
  store volatile i32 %word9, ptr %out9, align 4
  %out10 = getelementptr i8, ptr %context, i64 104
  %a_ptr10 = getelementptr i8, ptr %context, i64 68
  %a10 = load volatile float, ptr %a_ptr10, align 4
  %b_ptr10 = getelementptr i8, ptr %context, i64 72
  %b10 = load volatile float, ptr %b_ptr10, align 4
  %v10 = call i1 @llvm.experimental.constrained.fcmp.f32(float %a10, float %b10, metadata !"oeq", metadata !"fpexcept.strict") strictfp
  %word10 = zext i1 %v10 to i32
  store volatile i32 %word10, ptr %out10, align 4
  %out11 = getelementptr i8, ptr %context, i64 108
  %literal11 = bitcast i32 1262485504 to float
  %v11 = call float asm sideeffect "", "=x,0,~{memory}"(float %literal11) strictfp
  store volatile float %v11, ptr %out11, align 4
  %out12 = getelementptr i8, ptr %context, i64 112
  %a_ptr12 = getelementptr i8, ptr %context, i64 88
  %a12 = load volatile float, ptr %a_ptr12, align 4
  %b_ptr12 = getelementptr i8, ptr %context, i64 108
  %b12 = load volatile float, ptr %b_ptr12, align 4
  %v12 = call float @llvm.experimental.constrained.fadd.f32(float %a12, float %b12, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  store volatile float %v12, ptr %out12, align 4
  %out13 = getelementptr i8, ptr %context, i64 116
  %literal13 = bitcast i32 1262485504 to float
  %v13 = call float asm sideeffect "", "=x,0,~{memory}"(float %literal13) strictfp
  store volatile float %v13, ptr %out13, align 4
  %out14 = getelementptr i8, ptr %context, i64 120
  %a_ptr14 = getelementptr i8, ptr %context, i64 112
  %a14 = load volatile float, ptr %a_ptr14, align 4
  %b_ptr14 = getelementptr i8, ptr %context, i64 116
  %b14 = load volatile float, ptr %b_ptr14, align 4
  %v14 = call float @llvm.experimental.constrained.fsub.f32(float %a14, float %b14, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  store volatile float %v14, ptr %out14, align 4
  %out15 = getelementptr i8, ptr %context, i64 124
  %a_ptr15 = getelementptr i8, ptr %context, i64 88
  %a15 = load volatile float, ptr %a_ptr15, align 4
  %b_ptr15 = getelementptr i8, ptr %context, i64 120
  %b15 = load volatile float, ptr %b_ptr15, align 4
  %v15 = call float @llvm.experimental.constrained.fsub.f32(float %a15, float %b15, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  store volatile float %v15, ptr %out15, align 4
  %out16 = getelementptr i8, ptr %context, i64 128
  %literal16 = bitcast i32 1262485504 to float
  %v16 = call float asm sideeffect "", "=x,0,~{memory}"(float %literal16) strictfp
  store volatile float %v16, ptr %out16, align 4
  %out17 = getelementptr i8, ptr %context, i64 132
  %a_ptr17 = getelementptr i8, ptr %context, i64 124
  %a17 = load volatile float, ptr %a_ptr17, align 4
  %b_ptr17 = getelementptr i8, ptr %context, i64 128
  %b17 = load volatile float, ptr %b_ptr17, align 4
  %v17 = call float @llvm.experimental.constrained.fadd.f32(float %a17, float %b17, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  store volatile float %v17, ptr %out17, align 4
  %out18 = getelementptr i8, ptr %context, i64 136
  %literal18 = bitcast i32 1262485504 to float
  %v18 = call float asm sideeffect "", "=x,0,~{memory}"(float %literal18) strictfp
  store volatile float %v18, ptr %out18, align 4
  %out19 = getelementptr i8, ptr %context, i64 140
  %a_ptr19 = getelementptr i8, ptr %context, i64 132
  %a19 = load volatile float, ptr %a_ptr19, align 4
  %b_ptr19 = getelementptr i8, ptr %context, i64 136
  %b19 = load volatile float, ptr %b_ptr19, align 4
  %v19 = call float @llvm.experimental.constrained.fsub.f32(float %a19, float %b19, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  store volatile float %v19, ptr %out19, align 4
  %out20 = getelementptr i8, ptr %context, i64 144
  %a_ptr20 = getelementptr i8, ptr %context, i64 124
  %a20 = load volatile float, ptr %a_ptr20, align 4
  %b_ptr20 = getelementptr i8, ptr %context, i64 140
  %b20 = load volatile float, ptr %b_ptr20, align 4
  %v20 = call float @llvm.experimental.constrained.fsub.f32(float %a20, float %b20, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  store volatile float %v20, ptr %out20, align 4
  %out21 = getelementptr i8, ptr %context, i64 148
  %literal21 = bitcast i32 1056964608 to float
  %v21 = call float asm sideeffect "", "=x,0,~{memory}"(float %literal21) strictfp
  store volatile float %v21, ptr %out21, align 4
  %out22 = getelementptr i8, ptr %context, i64 152
  %a_ptr22 = getelementptr i8, ptr %context, i64 148
  %a22 = load volatile float, ptr %a_ptr22, align 4
  %b_ptr22 = getelementptr i8, ptr %context, i64 144
  %b22 = load volatile float, ptr %b_ptr22, align 4
  %v22 = call float @llvm.experimental.constrained.fsub.f32(float %a22, float %b22, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  store volatile float %v22, ptr %out22, align 4
  %out23 = getelementptr i8, ptr %context, i64 156
  %literal23 = bitcast i32 1056964608 to float
  %v23 = call float asm sideeffect "", "=x,0,~{memory}"(float %literal23) strictfp
  store volatile float %v23, ptr %out23, align 4
  %out24 = getelementptr i8, ptr %context, i64 160
  %a_ptr24 = getelementptr i8, ptr %context, i64 156
  %a24 = load volatile float, ptr %a_ptr24, align 4
  %bits24 = bitcast float %a24 to i32
  %neg24 = xor i32 %bits24, -2147483648
  %v24 = bitcast i32 %neg24 to float
  store volatile float %v24, ptr %out24, align 4
  %out25 = getelementptr i8, ptr %context, i64 164
  %a_ptr25 = getelementptr i8, ptr %context, i64 160
  %a25 = load volatile float, ptr %a_ptr25, align 4
  %b_ptr25 = getelementptr i8, ptr %context, i64 144
  %b25 = load volatile float, ptr %b_ptr25, align 4
  %v25 = call float @llvm.experimental.constrained.fsub.f32(float %a25, float %b25, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  store volatile float %v25, ptr %out25, align 4
  %out26 = getelementptr i8, ptr %context, i64 168
  %a_ptr26 = getelementptr i8, ptr %context, i64 152
  %a26 = load volatile float, ptr %a_ptr26, align 4
  %b_ptr26 = getelementptr i8, ptr %context, i64 144
  %b26 = load volatile float, ptr %b_ptr26, align 4
  %v26 = call i1 @llvm.experimental.constrained.fcmp.f32(float %a26, float %b26, metadata !"olt", metadata !"fpexcept.strict") strictfp
  %word26 = zext i1 %v26 to i32
  store volatile i32 %word26, ptr %out26, align 4
  %out27 = getelementptr i8, ptr %context, i64 172
  %a_ptr27 = getelementptr i8, ptr %context, i64 164
  %a27 = load volatile float, ptr %a_ptr27, align 4
  %b_ptr27 = getelementptr i8, ptr %context, i64 144
  %b27 = load volatile float, ptr %b_ptr27, align 4
  %v27 = call i1 @llvm.experimental.constrained.fcmp.f32(float %a27, float %b27, metadata !"ogt", metadata !"fpexcept.strict") strictfp
  %word27 = zext i1 %v27 to i32
  store volatile i32 %word27, ptr %out27, align 4
  %out28 = getelementptr i8, ptr %context, i64 176
  %c_ptr28 = getelementptr i8, ptr %context, i64 172
  %c_word28 = load volatile i32, ptr %c_ptr28, align 4
  %c28 = icmp ne i32 %c_word28, 0
  %a_ptr28 = getelementptr i8, ptr %context, i64 164
  %a28 = load volatile float, ptr %a_ptr28, align 4
  %b_ptr28 = getelementptr i8, ptr %context, i64 144
  %b28 = load volatile float, ptr %b_ptr28, align 4
  %v28 = select i1 %c28, float %a28, float %b28
  store volatile float %v28, ptr %out28, align 4
  %out29 = getelementptr i8, ptr %context, i64 180
  %c_ptr29 = getelementptr i8, ptr %context, i64 168
  %c_word29 = load volatile i32, ptr %c_ptr29, align 4
  %c29 = icmp ne i32 %c_word29, 0
  %a_ptr29 = getelementptr i8, ptr %context, i64 152
  %a29 = load volatile float, ptr %a_ptr29, align 4
  %b_ptr29 = getelementptr i8, ptr %context, i64 176
  %b29 = load volatile float, ptr %b_ptr29, align 4
  %v29 = select i1 %c29, float %a29, float %b29
  store volatile float %v29, ptr %out29, align 4
  %out30 = getelementptr i8, ptr %context, i64 184
  %a_ptr30 = getelementptr i8, ptr %context, i64 180
  %a30 = load volatile float, ptr %a_ptr30, align 4
  %b_ptr30 = getelementptr i8, ptr %context, i64 180
  %b30 = load volatile float, ptr %b_ptr30, align 4
  %v30 = call float @llvm.experimental.constrained.fmul.f32(float %a30, float %b30, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  store volatile float %v30, ptr %out30, align 4
  %out31 = getelementptr i8, ptr %context, i64 188
  %literal31 = bitcast i32 1086918619 to float
  %v31 = call float asm sideeffect "", "=x,0,~{memory}"(float %literal31) strictfp
  store volatile float %v31, ptr %out31, align 4
  %out32 = getelementptr i8, ptr %context, i64 192
  %a_ptr32 = getelementptr i8, ptr %context, i64 180
  %a32 = load volatile float, ptr %a_ptr32, align 4
  %b_ptr32 = getelementptr i8, ptr %context, i64 188
  %b32 = load volatile float, ptr %b_ptr32, align 4
  %v32 = call float @llvm.experimental.constrained.fmul.f32(float %a32, float %b32, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  store volatile float %v32, ptr %out32, align 4
  %out33 = getelementptr i8, ptr %context, i64 196
  %literal33 = bitcast i32 878679599 to float
  %v33 = call float asm sideeffect "", "=x,0,~{memory}"(float %literal33) strictfp
  store volatile float %v33, ptr %out33, align 4
  %out34 = getelementptr i8, ptr %context, i64 200
  %a_ptr34 = getelementptr i8, ptr %context, i64 196
  %a34 = load volatile float, ptr %a_ptr34, align 4
  %bits34 = bitcast float %a34 to i32
  %neg34 = xor i32 %bits34, -2147483648
  %v34 = bitcast i32 %neg34 to float
  store volatile float %v34, ptr %out34, align 4
  %out35 = getelementptr i8, ptr %context, i64 204
  %literal35 = bitcast i32 1109745121 to float
  %v35 = call float asm sideeffect "", "=x,0,~{memory}"(float %literal35) strictfp
  store volatile float %v35, ptr %out35, align 4
  %out36 = getelementptr i8, ptr %context, i64 208
  %a_ptr36 = getelementptr i8, ptr %context, i64 204
  %a36 = load volatile float, ptr %a_ptr36, align 4
  %bits36 = bitcast float %a36 to i32
  %neg36 = xor i32 %bits36, -2147483648
  %v36 = bitcast i32 %neg36 to float
  store volatile float %v36, ptr %out36, align 4
  %out37 = getelementptr i8, ptr %context, i64 212
  %literal37 = bitcast i32 1117992024 to float
  %v37 = call float asm sideeffect "", "=x,0,~{memory}"(float %literal37) strictfp
  store volatile float %v37, ptr %out37, align 4
  %out38 = getelementptr i8, ptr %context, i64 216
  %literal38 = bitcast i32 1117333093 to float
  %v38 = call float asm sideeffect "", "=x,0,~{memory}"(float %literal38) strictfp
  store volatile float %v38, ptr %out38, align 4
  %out39 = getelementptr i8, ptr %context, i64 220
  %a_ptr39 = getelementptr i8, ptr %context, i64 216
  %a39 = load volatile float, ptr %a_ptr39, align 4
  %bits39 = bitcast float %a39 to i32
  %neg39 = xor i32 %bits39, -2147483648
  %v39 = bitcast i32 %neg39 to float
  store volatile float %v39, ptr %out39, align 4
  %out40 = getelementptr i8, ptr %context, i64 224
  %literal40 = bitcast i32 1109317624 to float
  %v40 = call float asm sideeffect "", "=x,0,~{memory}"(float %literal40) strictfp
  store volatile float %v40, ptr %out40, align 4
  %out41 = getelementptr i8, ptr %context, i64 228
  %a_ptr41 = getelementptr i8, ptr %context, i64 184
  %a41 = load volatile float, ptr %a_ptr41, align 4
  %b_ptr41 = getelementptr i8, ptr %context, i64 224
  %b41 = load volatile float, ptr %b_ptr41, align 4
  %v41 = call float @llvm.experimental.constrained.fmul.f32(float %a41, float %b41, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  store volatile float %v41, ptr %out41, align 4
  %out42 = getelementptr i8, ptr %context, i64 232
  %a_ptr42 = getelementptr i8, ptr %context, i64 220
  %a42 = load volatile float, ptr %a_ptr42, align 4
  %b_ptr42 = getelementptr i8, ptr %context, i64 228
  %b42 = load volatile float, ptr %b_ptr42, align 4
  %v42 = call float @llvm.experimental.constrained.fadd.f32(float %a42, float %b42, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  store volatile float %v42, ptr %out42, align 4
  %out43 = getelementptr i8, ptr %context, i64 236
  %a_ptr43 = getelementptr i8, ptr %context, i64 184
  %a43 = load volatile float, ptr %a_ptr43, align 4
  %b_ptr43 = getelementptr i8, ptr %context, i64 232
  %b43 = load volatile float, ptr %b_ptr43, align 4
  %v43 = call float @llvm.experimental.constrained.fmul.f32(float %a43, float %b43, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  store volatile float %v43, ptr %out43, align 4
  %out44 = getelementptr i8, ptr %context, i64 240
  %a_ptr44 = getelementptr i8, ptr %context, i64 212
  %a44 = load volatile float, ptr %a_ptr44, align 4
  %b_ptr44 = getelementptr i8, ptr %context, i64 236
  %b44 = load volatile float, ptr %b_ptr44, align 4
  %v44 = call float @llvm.experimental.constrained.fadd.f32(float %a44, float %b44, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  store volatile float %v44, ptr %out44, align 4
  %out45 = getelementptr i8, ptr %context, i64 244
  %a_ptr45 = getelementptr i8, ptr %context, i64 184
  %a45 = load volatile float, ptr %a_ptr45, align 4
  %b_ptr45 = getelementptr i8, ptr %context, i64 240
  %b45 = load volatile float, ptr %b_ptr45, align 4
  %v45 = call float @llvm.experimental.constrained.fmul.f32(float %a45, float %b45, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  store volatile float %v45, ptr %out45, align 4
  %out46 = getelementptr i8, ptr %context, i64 248
  %a_ptr46 = getelementptr i8, ptr %context, i64 208
  %a46 = load volatile float, ptr %a_ptr46, align 4
  %b_ptr46 = getelementptr i8, ptr %context, i64 244
  %b46 = load volatile float, ptr %b_ptr46, align 4
  %v46 = call float @llvm.experimental.constrained.fadd.f32(float %a46, float %b46, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  store volatile float %v46, ptr %out46, align 4
  %out47 = getelementptr i8, ptr %context, i64 252
  %a_ptr47 = getelementptr i8, ptr %context, i64 184
  %a47 = load volatile float, ptr %a_ptr47, align 4
  %b_ptr47 = getelementptr i8, ptr %context, i64 248
  %b47 = load volatile float, ptr %b_ptr47, align 4
  %v47 = call float @llvm.experimental.constrained.fmul.f32(float %a47, float %b47, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  store volatile float %v47, ptr %out47, align 4
  %out48 = getelementptr i8, ptr %context, i64 256
  %a_ptr48 = getelementptr i8, ptr %context, i64 200
  %a48 = load volatile float, ptr %a_ptr48, align 4
  %b_ptr48 = getelementptr i8, ptr %context, i64 252
  %b48 = load volatile float, ptr %b_ptr48, align 4
  %v48 = call float @llvm.experimental.constrained.fadd.f32(float %a48, float %b48, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  store volatile float %v48, ptr %out48, align 4
  %out49 = getelementptr i8, ptr %context, i64 260
  %a_ptr49 = getelementptr i8, ptr %context, i64 180
  %a49 = load volatile float, ptr %a_ptr49, align 4
  %b_ptr49 = getelementptr i8, ptr %context, i64 256
  %b49 = load volatile float, ptr %b_ptr49, align 4
  %v49 = call float @llvm.experimental.constrained.fmul.f32(float %a49, float %b49, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  store volatile float %v49, ptr %out49, align 4
  %out50 = getelementptr i8, ptr %context, i64 264
  %a_ptr50 = getelementptr i8, ptr %context, i64 192
  %a50 = load volatile float, ptr %a_ptr50, align 4
  %b_ptr50 = getelementptr i8, ptr %context, i64 260
  %b50 = load volatile float, ptr %b_ptr50, align 4
  %v50 = call float @llvm.experimental.constrained.fadd.f32(float %a50, float %b50, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  store volatile float %v50, ptr %out50, align 4
  %out51 = getelementptr i8, ptr %context, i64 268
  %a_ptr51 = getelementptr i8, ptr %context, i64 264
  %a51 = load volatile float, ptr %a_ptr51, align 4
  %bits51 = bitcast float %a51 to i32
  %neg51 = xor i32 %bits51, -2147483648
  %v51 = bitcast i32 %neg51 to float
  store volatile float %v51, ptr %out51, align 4
  %out52 = getelementptr i8, ptr %context, i64 272
  %a_ptr52 = getelementptr i8, ptr %context, i64 264
  %a52 = load volatile float, ptr %a_ptr52, align 4
  %b_ptr52 = getelementptr i8, ptr %context, i64 268
  %b52 = load volatile float, ptr %b_ptr52, align 4
  %v52 = call i1 @llvm.experimental.constrained.fcmp.f32(float %a52, float %b52, metadata !"oeq", metadata !"fpexcept.strict") strictfp
  %word52 = zext i1 %v52 to i32
  store volatile i32 %word52, ptr %out52, align 4
  %out53 = getelementptr i8, ptr %context, i64 276
  %literal53 = bitcast i32 0 to float
  %v53 = call float asm sideeffect "", "=x,0,~{memory}"(float %literal53) strictfp
  store volatile float %v53, ptr %out53, align 4
  %out54 = getelementptr i8, ptr %context, i64 280
  %a_ptr54 = getelementptr i8, ptr %context, i64 88
  %a54 = load volatile float, ptr %a_ptr54, align 4
  %b_ptr54 = getelementptr i8, ptr %context, i64 276
  %b54 = load volatile float, ptr %b_ptr54, align 4
  %v54 = call float @llvm.experimental.constrained.fmul.f32(float %a54, float %b54, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  store volatile float %v54, ptr %out54, align 4
  %out55 = getelementptr i8, ptr %context, i64 284
  %c_ptr55 = getelementptr i8, ptr %context, i64 272
  %c_word55 = load volatile i32, ptr %c_ptr55, align 4
  %c55 = icmp ne i32 %c_word55, 0
  %a_ptr55 = getelementptr i8, ptr %context, i64 280
  %a55 = load volatile float, ptr %a_ptr55, align 4
  %b_ptr55 = getelementptr i8, ptr %context, i64 264
  %b55 = load volatile float, ptr %b_ptr55, align 4
  %v55 = select i1 %c55, float %a55, float %b55
  store volatile float %v55, ptr %out55, align 4
  %out56 = getelementptr i8, ptr %context, i64 288
  %a_ptr56 = getelementptr i8, ptr %context, i64 284
  %a56 = load volatile float, ptr %a_ptr56, align 4
  %b_ptr56 = getelementptr i8, ptr %context, i64 80
  %b56 = load volatile float, ptr %b_ptr56, align 4
  %v56 = call float @llvm.experimental.constrained.fmul.f32(float %a56, float %b56, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  store volatile float %v56, ptr %out56, align 4
  %out57 = getelementptr i8, ptr %context, i64 292
  %a_ptr57 = getelementptr i8, ptr %context, i64 288
  %a57 = load volatile float, ptr %a_ptr57, align 4
  %b_ptr57 = getelementptr i8, ptr %context, i64 84
  %b57 = load volatile float, ptr %b_ptr57, align 4
  %v57 = call float @llvm.experimental.constrained.fmul.f32(float %a57, float %b57, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  store volatile float %v57, ptr %out57, align 4
  %out58 = getelementptr i8, ptr %context, i64 296
  %v58 = call float asm sideeffect "", "=x,0,~{memory}"(float %sample_rate) strictfp
  store volatile float %v58, ptr %out58, align 4
  %out59 = getelementptr i8, ptr %context, i64 300
  %a_ptr59 = getelementptr i8, ptr %context, i64 76
  %a59 = load volatile float, ptr %a_ptr59, align 4
  %b_ptr59 = getelementptr i8, ptr %context, i64 296
  %b59 = load volatile float, ptr %b_ptr59, align 4
  %v59 = call float @llvm.experimental.constrained.fdiv.f32(float %a59, float %b59, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  store volatile float %v59, ptr %out59, align 4
  %out60 = getelementptr i8, ptr %context, i64 304
  %a_ptr60 = getelementptr i8, ptr %context, i64 88
  %a60 = load volatile float, ptr %a_ptr60, align 4
  %b_ptr60 = getelementptr i8, ptr %context, i64 300
  %b60 = load volatile float, ptr %b_ptr60, align 4
  %v60 = call float @llvm.experimental.constrained.fadd.f32(float %a60, float %b60, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  store volatile float %v60, ptr %out60, align 4
  %out61 = getelementptr i8, ptr %context, i64 308
  %literal61 = bitcast i32 1065353216 to float
  %v61 = call float asm sideeffect "", "=x,0,~{memory}"(float %literal61) strictfp
  store volatile float %v61, ptr %out61, align 4
  %out62 = getelementptr i8, ptr %context, i64 312
  %a_ptr62 = getelementptr i8, ptr %context, i64 304
  %a62 = load volatile float, ptr %a_ptr62, align 4
  %b_ptr62 = getelementptr i8, ptr %context, i64 308
  %b62 = load volatile float, ptr %b_ptr62, align 4
  %v62 = call i1 @llvm.experimental.constrained.fcmp.f32(float %a62, float %b62, metadata !"oge", metadata !"fpexcept.strict") strictfp
  %word62 = zext i1 %v62 to i32
  store volatile i32 %word62, ptr %out62, align 4
  %out63 = getelementptr i8, ptr %context, i64 316
  %literal63 = bitcast i32 1065353216 to float
  %v63 = call float asm sideeffect "", "=x,0,~{memory}"(float %literal63) strictfp
  store volatile float %v63, ptr %out63, align 4
  %out64 = getelementptr i8, ptr %context, i64 320
  %a_ptr64 = getelementptr i8, ptr %context, i64 304
  %a64 = load volatile float, ptr %a_ptr64, align 4
  %b_ptr64 = getelementptr i8, ptr %context, i64 316
  %b64 = load volatile float, ptr %b_ptr64, align 4
  %v64 = call float @llvm.experimental.constrained.fsub.f32(float %a64, float %b64, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  store volatile float %v64, ptr %out64, align 4
  %out65 = getelementptr i8, ptr %context, i64 324
  %c_ptr65 = getelementptr i8, ptr %context, i64 312
  %c_word65 = load volatile i32, ptr %c_ptr65, align 4
  %c65 = icmp ne i32 %c_word65, 0
  %a_ptr65 = getelementptr i8, ptr %context, i64 320
  %a65 = load volatile float, ptr %a_ptr65, align 4
  %b_ptr65 = getelementptr i8, ptr %context, i64 304
  %b65 = load volatile float, ptr %b_ptr65, align 4
  %v65 = select i1 %c65, float %a65, float %b65
  store volatile float %v65, ptr %out65, align 4
  %out66 = getelementptr i8, ptr %context, i64 328
  %v66 = or i32 0, 1
  store volatile i32 %v66, ptr %out66, align 4
  %out67 = getelementptr i8, ptr %context, i64 332
  %a_ptr67 = getelementptr i8, ptr %context, i64 92
  %a67 = load volatile i32, ptr %a_ptr67, align 4
  %b_ptr67 = getelementptr i8, ptr %context, i64 328
  %b67 = load volatile i32, ptr %b_ptr67, align 4
  %v67 = add i32 %a67, %b67
  store volatile i32 %v67, ptr %out67, align 4
  %out68 = getelementptr i8, ptr %context, i64 336
  %a_ptr68 = getelementptr i8, ptr %context, i64 68
  %a68 = load volatile float, ptr %a_ptr68, align 4
  %b_ptr68 = getelementptr i8, ptr %context, i64 72
  %b68 = load volatile float, ptr %b_ptr68, align 4
  %v68 = call i1 @llvm.experimental.constrained.fcmp.f32(float %a68, float %b68, metadata !"une", metadata !"fpexcept.strict") strictfp
  %word68 = zext i1 %v68 to i32
  store volatile i32 %word68, ptr %out68, align 4
  %out69 = getelementptr i8, ptr %context, i64 340
  %ptr69 = getelementptr i8, ptr %context, i64 0
  %v69 = load volatile float, ptr %ptr69, align 4
  store volatile float %v69, ptr %out69, align 4
  %out70 = getelementptr i8, ptr %context, i64 344
  %c_ptr70 = getelementptr i8, ptr %context, i64 104
  %c_word70 = load volatile i32, ptr %c_ptr70, align 4
  %c70 = icmp ne i32 %c_word70, 0
  %a_ptr70 = getelementptr i8, ptr %context, i64 340
  %a70 = load volatile float, ptr %a_ptr70, align 4
  %b_ptr70 = getelementptr i8, ptr %context, i64 324
  %b70 = load volatile float, ptr %b_ptr70, align 4
  %v70 = select i1 %c70, float %a70, float %b70
  store volatile float %v70, ptr %out70, align 4
  %out71 = getelementptr i8, ptr %context, i64 348
  %ptr71 = getelementptr i8, ptr %context, i64 4
  %v71 = load volatile i32, ptr %ptr71, align 4
  store volatile i32 %v71, ptr %out71, align 4
  %out72 = getelementptr i8, ptr %context, i64 352
  %c_ptr72 = getelementptr i8, ptr %context, i64 104
  %c_word72 = load volatile i32, ptr %c_ptr72, align 4
  %c72 = icmp ne i32 %c_word72, 0
  %a_ptr72 = getelementptr i8, ptr %context, i64 348
  %a72 = load volatile i32, ptr %a_ptr72, align 4
  %b_ptr72 = getelementptr i8, ptr %context, i64 332
  %b72 = load volatile i32, ptr %b_ptr72, align 4
  %v72 = select i1 %c72, i32 %a72, i32 %b72
  store volatile i32 %v72, ptr %out72, align 4
  %out73 = getelementptr i8, ptr %context, i64 356
  %ptr73 = getelementptr i8, ptr %context, i64 8
  %v73 = load volatile float, ptr %ptr73, align 4
  store volatile float %v73, ptr %out73, align 4
  %out74 = getelementptr i8, ptr %context, i64 360
  %c_ptr74 = getelementptr i8, ptr %context, i64 104
  %c_word74 = load volatile i32, ptr %c_ptr74, align 4
  %c74 = icmp ne i32 %c_word74, 0
  %a_ptr74 = getelementptr i8, ptr %context, i64 356
  %a74 = load volatile float, ptr %a_ptr74, align 4
  %b_ptr74 = getelementptr i8, ptr %context, i64 68
  %b74 = load volatile float, ptr %b_ptr74, align 4
  %v74 = select i1 %c74, float %a74, float %b74
  store volatile float %v74, ptr %out74, align 4
  %out75 = getelementptr i8, ptr %context, i64 364
  %ptr75 = getelementptr i8, ptr %context, i64 12
  %state_word75 = load volatile i32, ptr %ptr75, align 4
  %v75 = icmp ne i32 %state_word75, 0
  %word75 = zext i1 %v75 to i32
  store volatile i32 %word75, ptr %out75, align 4
  %out76 = getelementptr i8, ptr %context, i64 368
  %c_ptr76 = getelementptr i8, ptr %context, i64 104
  %c_word76 = load volatile i32, ptr %c_ptr76, align 4
  %c76 = icmp ne i32 %c_word76, 0
  %a_ptr76 = getelementptr i8, ptr %context, i64 364
  %a_word76 = load volatile i32, ptr %a_ptr76, align 4
  %a76 = icmp ne i32 %a_word76, 0
  %b_ptr76 = getelementptr i8, ptr %context, i64 336
  %b_word76 = load volatile i32, ptr %b_ptr76, align 4
  %b76 = icmp ne i32 %b_word76, 0
  %v76 = select i1 %c76, i1 %a76, i1 %b76
  %word76 = zext i1 %v76 to i32
  store volatile i32 %word76, ptr %out76, align 4
  %out77 = getelementptr i8, ptr %context, i64 372
  %a_ptr77 = getelementptr i8, ptr %context, i64 64
  %a77 = load volatile float, ptr %a_ptr77, align 4
  %b_ptr77 = getelementptr i8, ptr %context, i64 292
  %b77 = load volatile float, ptr %b_ptr77, align 4
  %v77 = call float @llvm.experimental.constrained.fadd.f32(float %a77, float %b77, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  store volatile float %v77, ptr %out77, align 4
  %out78 = getelementptr i8, ptr %context, i64 376
  %c_ptr78 = getelementptr i8, ptr %context, i64 104
  %c_word78 = load volatile i32, ptr %c_ptr78, align 4
  %c78 = icmp ne i32 %c_word78, 0
  %a_ptr78 = getelementptr i8, ptr %context, i64 64
  %a78 = load volatile float, ptr %a_ptr78, align 4
  %b_ptr78 = getelementptr i8, ptr %context, i64 372
  %b78 = load volatile float, ptr %b_ptr78, align 4
  %v78 = select i1 %c78, float %a78, float %b78
  store volatile float %v78, ptr %out78, align 4
  %out79 = getelementptr i8, ptr %context, i64 380
  %ptr79 = getelementptr i8, ptr %parameters, i64 16
  %v79 = load volatile float, ptr %ptr79, align 4
  store volatile float %v79, ptr %out79, align 4
  %out80 = getelementptr i8, ptr %context, i64 384
  %ptr80 = getelementptr i8, ptr %parameters, i64 20
  %v80 = load volatile float, ptr %ptr80, align 4
  store volatile float %v80, ptr %out80, align 4
  %out81 = getelementptr i8, ptr %context, i64 388
  %ptr81 = getelementptr i8, ptr %parameters, i64 24
  %v81 = load volatile float, ptr %ptr81, align 4
  store volatile float %v81, ptr %out81, align 4
  %out82 = getelementptr i8, ptr %context, i64 392
  %ptr82 = getelementptr i8, ptr %parameters, i64 28
  %v82 = load volatile float, ptr %ptr82, align 4
  store volatile float %v82, ptr %out82, align 4
  %out83 = getelementptr i8, ptr %context, i64 396
  %ptr83 = getelementptr i8, ptr %parameters, i64 64
  %v83 = load volatile float, ptr %ptr83, align 4
  store volatile float %v83, ptr %out83, align 4
  %out84 = getelementptr i8, ptr %context, i64 400
  %ptr84 = getelementptr i8, ptr %context, i64 16
  %v84 = load volatile float, ptr %ptr84, align 4
  store volatile float %v84, ptr %out84, align 4
  %out85 = getelementptr i8, ptr %context, i64 404
  %ptr85 = getelementptr i8, ptr %context, i64 20
  %v85 = load volatile i32, ptr %ptr85, align 4
  store volatile i32 %v85, ptr %out85, align 4
  %out86 = getelementptr i8, ptr %context, i64 408
  %ptr86 = getelementptr i8, ptr %context, i64 24
  %v86 = load volatile float, ptr %ptr86, align 4
  store volatile float %v86, ptr %out86, align 4
  %out87 = getelementptr i8, ptr %context, i64 412
  %ptr87 = getelementptr i8, ptr %context, i64 28
  %state_word87 = load volatile i32, ptr %ptr87, align 4
  %v87 = icmp ne i32 %state_word87, 0
  %word87 = zext i1 %v87 to i32
  store volatile i32 %word87, ptr %out87, align 4
  %out88 = getelementptr i8, ptr %context, i64 416
  %a_ptr88 = getelementptr i8, ptr %context, i64 380
  %a88 = load volatile float, ptr %a_ptr88, align 4
  %b_ptr88 = getelementptr i8, ptr %context, i64 384
  %b88 = load volatile float, ptr %b_ptr88, align 4
  %v88 = call i1 @llvm.experimental.constrained.fcmp.f32(float %a88, float %b88, metadata !"oeq", metadata !"fpexcept.strict") strictfp
  %word88 = zext i1 %v88 to i32
  store volatile i32 %word88, ptr %out88, align 4
  %out89 = getelementptr i8, ptr %context, i64 420
  %literal89 = bitcast i32 1262485504 to float
  %v89 = call float asm sideeffect "", "=x,0,~{memory}"(float %literal89) strictfp
  store volatile float %v89, ptr %out89, align 4
  %out90 = getelementptr i8, ptr %context, i64 424
  %a_ptr90 = getelementptr i8, ptr %context, i64 400
  %a90 = load volatile float, ptr %a_ptr90, align 4
  %b_ptr90 = getelementptr i8, ptr %context, i64 420
  %b90 = load volatile float, ptr %b_ptr90, align 4
  %v90 = call float @llvm.experimental.constrained.fadd.f32(float %a90, float %b90, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  store volatile float %v90, ptr %out90, align 4
  %out91 = getelementptr i8, ptr %context, i64 428
  %literal91 = bitcast i32 1262485504 to float
  %v91 = call float asm sideeffect "", "=x,0,~{memory}"(float %literal91) strictfp
  store volatile float %v91, ptr %out91, align 4
  %out92 = getelementptr i8, ptr %context, i64 432
  %a_ptr92 = getelementptr i8, ptr %context, i64 424
  %a92 = load volatile float, ptr %a_ptr92, align 4
  %b_ptr92 = getelementptr i8, ptr %context, i64 428
  %b92 = load volatile float, ptr %b_ptr92, align 4
  %v92 = call float @llvm.experimental.constrained.fsub.f32(float %a92, float %b92, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  store volatile float %v92, ptr %out92, align 4
  %out93 = getelementptr i8, ptr %context, i64 436
  %a_ptr93 = getelementptr i8, ptr %context, i64 400
  %a93 = load volatile float, ptr %a_ptr93, align 4
  %b_ptr93 = getelementptr i8, ptr %context, i64 432
  %b93 = load volatile float, ptr %b_ptr93, align 4
  %v93 = call float @llvm.experimental.constrained.fsub.f32(float %a93, float %b93, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  store volatile float %v93, ptr %out93, align 4
  %out94 = getelementptr i8, ptr %context, i64 440
  %literal94 = bitcast i32 1262485504 to float
  %v94 = call float asm sideeffect "", "=x,0,~{memory}"(float %literal94) strictfp
  store volatile float %v94, ptr %out94, align 4
  %out95 = getelementptr i8, ptr %context, i64 444
  %a_ptr95 = getelementptr i8, ptr %context, i64 436
  %a95 = load volatile float, ptr %a_ptr95, align 4
  %b_ptr95 = getelementptr i8, ptr %context, i64 440
  %b95 = load volatile float, ptr %b_ptr95, align 4
  %v95 = call float @llvm.experimental.constrained.fadd.f32(float %a95, float %b95, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  store volatile float %v95, ptr %out95, align 4
  %out96 = getelementptr i8, ptr %context, i64 448
  %literal96 = bitcast i32 1262485504 to float
  %v96 = call float asm sideeffect "", "=x,0,~{memory}"(float %literal96) strictfp
  store volatile float %v96, ptr %out96, align 4
  %out97 = getelementptr i8, ptr %context, i64 452
  %a_ptr97 = getelementptr i8, ptr %context, i64 444
  %a97 = load volatile float, ptr %a_ptr97, align 4
  %b_ptr97 = getelementptr i8, ptr %context, i64 448
  %b97 = load volatile float, ptr %b_ptr97, align 4
  %v97 = call float @llvm.experimental.constrained.fsub.f32(float %a97, float %b97, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  store volatile float %v97, ptr %out97, align 4
  %out98 = getelementptr i8, ptr %context, i64 456
  %a_ptr98 = getelementptr i8, ptr %context, i64 436
  %a98 = load volatile float, ptr %a_ptr98, align 4
  %b_ptr98 = getelementptr i8, ptr %context, i64 452
  %b98 = load volatile float, ptr %b_ptr98, align 4
  %v98 = call float @llvm.experimental.constrained.fsub.f32(float %a98, float %b98, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  store volatile float %v98, ptr %out98, align 4
  %out99 = getelementptr i8, ptr %context, i64 460
  %literal99 = bitcast i32 1056964608 to float
  %v99 = call float asm sideeffect "", "=x,0,~{memory}"(float %literal99) strictfp
  store volatile float %v99, ptr %out99, align 4
  %out100 = getelementptr i8, ptr %context, i64 464
  %a_ptr100 = getelementptr i8, ptr %context, i64 460
  %a100 = load volatile float, ptr %a_ptr100, align 4
  %b_ptr100 = getelementptr i8, ptr %context, i64 456
  %b100 = load volatile float, ptr %b_ptr100, align 4
  %v100 = call float @llvm.experimental.constrained.fsub.f32(float %a100, float %b100, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  store volatile float %v100, ptr %out100, align 4
  %out101 = getelementptr i8, ptr %context, i64 468
  %literal101 = bitcast i32 1056964608 to float
  %v101 = call float asm sideeffect "", "=x,0,~{memory}"(float %literal101) strictfp
  store volatile float %v101, ptr %out101, align 4
  %out102 = getelementptr i8, ptr %context, i64 472
  %a_ptr102 = getelementptr i8, ptr %context, i64 468
  %a102 = load volatile float, ptr %a_ptr102, align 4
  %bits102 = bitcast float %a102 to i32
  %neg102 = xor i32 %bits102, -2147483648
  %v102 = bitcast i32 %neg102 to float
  store volatile float %v102, ptr %out102, align 4
  %out103 = getelementptr i8, ptr %context, i64 476
  %a_ptr103 = getelementptr i8, ptr %context, i64 472
  %a103 = load volatile float, ptr %a_ptr103, align 4
  %b_ptr103 = getelementptr i8, ptr %context, i64 456
  %b103 = load volatile float, ptr %b_ptr103, align 4
  %v103 = call float @llvm.experimental.constrained.fsub.f32(float %a103, float %b103, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  store volatile float %v103, ptr %out103, align 4
  %out104 = getelementptr i8, ptr %context, i64 480
  %a_ptr104 = getelementptr i8, ptr %context, i64 464
  %a104 = load volatile float, ptr %a_ptr104, align 4
  %b_ptr104 = getelementptr i8, ptr %context, i64 456
  %b104 = load volatile float, ptr %b_ptr104, align 4
  %v104 = call i1 @llvm.experimental.constrained.fcmp.f32(float %a104, float %b104, metadata !"olt", metadata !"fpexcept.strict") strictfp
  %word104 = zext i1 %v104 to i32
  store volatile i32 %word104, ptr %out104, align 4
  %out105 = getelementptr i8, ptr %context, i64 484
  %a_ptr105 = getelementptr i8, ptr %context, i64 476
  %a105 = load volatile float, ptr %a_ptr105, align 4
  %b_ptr105 = getelementptr i8, ptr %context, i64 456
  %b105 = load volatile float, ptr %b_ptr105, align 4
  %v105 = call i1 @llvm.experimental.constrained.fcmp.f32(float %a105, float %b105, metadata !"ogt", metadata !"fpexcept.strict") strictfp
  %word105 = zext i1 %v105 to i32
  store volatile i32 %word105, ptr %out105, align 4
  %out106 = getelementptr i8, ptr %context, i64 488
  %c_ptr106 = getelementptr i8, ptr %context, i64 484
  %c_word106 = load volatile i32, ptr %c_ptr106, align 4
  %c106 = icmp ne i32 %c_word106, 0
  %a_ptr106 = getelementptr i8, ptr %context, i64 476
  %a106 = load volatile float, ptr %a_ptr106, align 4
  %b_ptr106 = getelementptr i8, ptr %context, i64 456
  %b106 = load volatile float, ptr %b_ptr106, align 4
  %v106 = select i1 %c106, float %a106, float %b106
  store volatile float %v106, ptr %out106, align 4
  %out107 = getelementptr i8, ptr %context, i64 492
  %c_ptr107 = getelementptr i8, ptr %context, i64 480
  %c_word107 = load volatile i32, ptr %c_ptr107, align 4
  %c107 = icmp ne i32 %c_word107, 0
  %a_ptr107 = getelementptr i8, ptr %context, i64 464
  %a107 = load volatile float, ptr %a_ptr107, align 4
  %b_ptr107 = getelementptr i8, ptr %context, i64 488
  %b107 = load volatile float, ptr %b_ptr107, align 4
  %v107 = select i1 %c107, float %a107, float %b107
  store volatile float %v107, ptr %out107, align 4
  %out108 = getelementptr i8, ptr %context, i64 496
  %a_ptr108 = getelementptr i8, ptr %context, i64 492
  %a108 = load volatile float, ptr %a_ptr108, align 4
  %b_ptr108 = getelementptr i8, ptr %context, i64 492
  %b108 = load volatile float, ptr %b_ptr108, align 4
  %v108 = call float @llvm.experimental.constrained.fmul.f32(float %a108, float %b108, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  store volatile float %v108, ptr %out108, align 4
  %out109 = getelementptr i8, ptr %context, i64 500
  %literal109 = bitcast i32 1086918619 to float
  %v109 = call float asm sideeffect "", "=x,0,~{memory}"(float %literal109) strictfp
  store volatile float %v109, ptr %out109, align 4
  %out110 = getelementptr i8, ptr %context, i64 504
  %a_ptr110 = getelementptr i8, ptr %context, i64 492
  %a110 = load volatile float, ptr %a_ptr110, align 4
  %b_ptr110 = getelementptr i8, ptr %context, i64 500
  %b110 = load volatile float, ptr %b_ptr110, align 4
  %v110 = call float @llvm.experimental.constrained.fmul.f32(float %a110, float %b110, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  store volatile float %v110, ptr %out110, align 4
  %out111 = getelementptr i8, ptr %context, i64 508
  %literal111 = bitcast i32 878679599 to float
  %v111 = call float asm sideeffect "", "=x,0,~{memory}"(float %literal111) strictfp
  store volatile float %v111, ptr %out111, align 4
  %out112 = getelementptr i8, ptr %context, i64 512
  %a_ptr112 = getelementptr i8, ptr %context, i64 508
  %a112 = load volatile float, ptr %a_ptr112, align 4
  %bits112 = bitcast float %a112 to i32
  %neg112 = xor i32 %bits112, -2147483648
  %v112 = bitcast i32 %neg112 to float
  store volatile float %v112, ptr %out112, align 4
  %out113 = getelementptr i8, ptr %context, i64 516
  %literal113 = bitcast i32 1109745121 to float
  %v113 = call float asm sideeffect "", "=x,0,~{memory}"(float %literal113) strictfp
  store volatile float %v113, ptr %out113, align 4
  %out114 = getelementptr i8, ptr %context, i64 520
  %a_ptr114 = getelementptr i8, ptr %context, i64 516
  %a114 = load volatile float, ptr %a_ptr114, align 4
  %bits114 = bitcast float %a114 to i32
  %neg114 = xor i32 %bits114, -2147483648
  %v114 = bitcast i32 %neg114 to float
  store volatile float %v114, ptr %out114, align 4
  %out115 = getelementptr i8, ptr %context, i64 524
  %literal115 = bitcast i32 1117992024 to float
  %v115 = call float asm sideeffect "", "=x,0,~{memory}"(float %literal115) strictfp
  store volatile float %v115, ptr %out115, align 4
  %out116 = getelementptr i8, ptr %context, i64 528
  %literal116 = bitcast i32 1117333093 to float
  %v116 = call float asm sideeffect "", "=x,0,~{memory}"(float %literal116) strictfp
  store volatile float %v116, ptr %out116, align 4
  %out117 = getelementptr i8, ptr %context, i64 532
  %a_ptr117 = getelementptr i8, ptr %context, i64 528
  %a117 = load volatile float, ptr %a_ptr117, align 4
  %bits117 = bitcast float %a117 to i32
  %neg117 = xor i32 %bits117, -2147483648
  %v117 = bitcast i32 %neg117 to float
  store volatile float %v117, ptr %out117, align 4
  %out118 = getelementptr i8, ptr %context, i64 536
  %literal118 = bitcast i32 1109317624 to float
  %v118 = call float asm sideeffect "", "=x,0,~{memory}"(float %literal118) strictfp
  store volatile float %v118, ptr %out118, align 4
  %out119 = getelementptr i8, ptr %context, i64 540
  %a_ptr119 = getelementptr i8, ptr %context, i64 496
  %a119 = load volatile float, ptr %a_ptr119, align 4
  %b_ptr119 = getelementptr i8, ptr %context, i64 536
  %b119 = load volatile float, ptr %b_ptr119, align 4
  %v119 = call float @llvm.experimental.constrained.fmul.f32(float %a119, float %b119, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  store volatile float %v119, ptr %out119, align 4
  %out120 = getelementptr i8, ptr %context, i64 544
  %a_ptr120 = getelementptr i8, ptr %context, i64 532
  %a120 = load volatile float, ptr %a_ptr120, align 4
  %b_ptr120 = getelementptr i8, ptr %context, i64 540
  %b120 = load volatile float, ptr %b_ptr120, align 4
  %v120 = call float @llvm.experimental.constrained.fadd.f32(float %a120, float %b120, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  store volatile float %v120, ptr %out120, align 4
  %out121 = getelementptr i8, ptr %context, i64 548
  %a_ptr121 = getelementptr i8, ptr %context, i64 496
  %a121 = load volatile float, ptr %a_ptr121, align 4
  %b_ptr121 = getelementptr i8, ptr %context, i64 544
  %b121 = load volatile float, ptr %b_ptr121, align 4
  %v121 = call float @llvm.experimental.constrained.fmul.f32(float %a121, float %b121, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  store volatile float %v121, ptr %out121, align 4
  %out122 = getelementptr i8, ptr %context, i64 552
  %a_ptr122 = getelementptr i8, ptr %context, i64 524
  %a122 = load volatile float, ptr %a_ptr122, align 4
  %b_ptr122 = getelementptr i8, ptr %context, i64 548
  %b122 = load volatile float, ptr %b_ptr122, align 4
  %v122 = call float @llvm.experimental.constrained.fadd.f32(float %a122, float %b122, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  store volatile float %v122, ptr %out122, align 4
  %out123 = getelementptr i8, ptr %context, i64 556
  %a_ptr123 = getelementptr i8, ptr %context, i64 496
  %a123 = load volatile float, ptr %a_ptr123, align 4
  %b_ptr123 = getelementptr i8, ptr %context, i64 552
  %b123 = load volatile float, ptr %b_ptr123, align 4
  %v123 = call float @llvm.experimental.constrained.fmul.f32(float %a123, float %b123, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  store volatile float %v123, ptr %out123, align 4
  %out124 = getelementptr i8, ptr %context, i64 560
  %a_ptr124 = getelementptr i8, ptr %context, i64 520
  %a124 = load volatile float, ptr %a_ptr124, align 4
  %b_ptr124 = getelementptr i8, ptr %context, i64 556
  %b124 = load volatile float, ptr %b_ptr124, align 4
  %v124 = call float @llvm.experimental.constrained.fadd.f32(float %a124, float %b124, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  store volatile float %v124, ptr %out124, align 4
  %out125 = getelementptr i8, ptr %context, i64 564
  %a_ptr125 = getelementptr i8, ptr %context, i64 496
  %a125 = load volatile float, ptr %a_ptr125, align 4
  %b_ptr125 = getelementptr i8, ptr %context, i64 560
  %b125 = load volatile float, ptr %b_ptr125, align 4
  %v125 = call float @llvm.experimental.constrained.fmul.f32(float %a125, float %b125, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  store volatile float %v125, ptr %out125, align 4
  %out126 = getelementptr i8, ptr %context, i64 568
  %a_ptr126 = getelementptr i8, ptr %context, i64 512
  %a126 = load volatile float, ptr %a_ptr126, align 4
  %b_ptr126 = getelementptr i8, ptr %context, i64 564
  %b126 = load volatile float, ptr %b_ptr126, align 4
  %v126 = call float @llvm.experimental.constrained.fadd.f32(float %a126, float %b126, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  store volatile float %v126, ptr %out126, align 4
  %out127 = getelementptr i8, ptr %context, i64 572
  %a_ptr127 = getelementptr i8, ptr %context, i64 492
  %a127 = load volatile float, ptr %a_ptr127, align 4
  %b_ptr127 = getelementptr i8, ptr %context, i64 568
  %b127 = load volatile float, ptr %b_ptr127, align 4
  %v127 = call float @llvm.experimental.constrained.fmul.f32(float %a127, float %b127, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  store volatile float %v127, ptr %out127, align 4
  %out128 = getelementptr i8, ptr %context, i64 576
  %a_ptr128 = getelementptr i8, ptr %context, i64 504
  %a128 = load volatile float, ptr %a_ptr128, align 4
  %b_ptr128 = getelementptr i8, ptr %context, i64 572
  %b128 = load volatile float, ptr %b_ptr128, align 4
  %v128 = call float @llvm.experimental.constrained.fadd.f32(float %a128, float %b128, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  store volatile float %v128, ptr %out128, align 4
  %out129 = getelementptr i8, ptr %context, i64 580
  %a_ptr129 = getelementptr i8, ptr %context, i64 576
  %a129 = load volatile float, ptr %a_ptr129, align 4
  %bits129 = bitcast float %a129 to i32
  %neg129 = xor i32 %bits129, -2147483648
  %v129 = bitcast i32 %neg129 to float
  store volatile float %v129, ptr %out129, align 4
  %out130 = getelementptr i8, ptr %context, i64 584
  %a_ptr130 = getelementptr i8, ptr %context, i64 576
  %a130 = load volatile float, ptr %a_ptr130, align 4
  %b_ptr130 = getelementptr i8, ptr %context, i64 580
  %b130 = load volatile float, ptr %b_ptr130, align 4
  %v130 = call i1 @llvm.experimental.constrained.fcmp.f32(float %a130, float %b130, metadata !"oeq", metadata !"fpexcept.strict") strictfp
  %word130 = zext i1 %v130 to i32
  store volatile i32 %word130, ptr %out130, align 4
  %out131 = getelementptr i8, ptr %context, i64 588
  %literal131 = bitcast i32 0 to float
  %v131 = call float asm sideeffect "", "=x,0,~{memory}"(float %literal131) strictfp
  store volatile float %v131, ptr %out131, align 4
  %out132 = getelementptr i8, ptr %context, i64 592
  %a_ptr132 = getelementptr i8, ptr %context, i64 400
  %a132 = load volatile float, ptr %a_ptr132, align 4
  %b_ptr132 = getelementptr i8, ptr %context, i64 588
  %b132 = load volatile float, ptr %b_ptr132, align 4
  %v132 = call float @llvm.experimental.constrained.fmul.f32(float %a132, float %b132, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  store volatile float %v132, ptr %out132, align 4
  %out133 = getelementptr i8, ptr %context, i64 596
  %c_ptr133 = getelementptr i8, ptr %context, i64 584
  %c_word133 = load volatile i32, ptr %c_ptr133, align 4
  %c133 = icmp ne i32 %c_word133, 0
  %a_ptr133 = getelementptr i8, ptr %context, i64 592
  %a133 = load volatile float, ptr %a_ptr133, align 4
  %b_ptr133 = getelementptr i8, ptr %context, i64 576
  %b133 = load volatile float, ptr %b_ptr133, align 4
  %v133 = select i1 %c133, float %a133, float %b133
  store volatile float %v133, ptr %out133, align 4
  %out134 = getelementptr i8, ptr %context, i64 600
  %a_ptr134 = getelementptr i8, ptr %context, i64 596
  %a134 = load volatile float, ptr %a_ptr134, align 4
  %b_ptr134 = getelementptr i8, ptr %context, i64 392
  %b134 = load volatile float, ptr %b_ptr134, align 4
  %v134 = call float @llvm.experimental.constrained.fmul.f32(float %a134, float %b134, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  store volatile float %v134, ptr %out134, align 4
  %out135 = getelementptr i8, ptr %context, i64 604
  %a_ptr135 = getelementptr i8, ptr %context, i64 600
  %a135 = load volatile float, ptr %a_ptr135, align 4
  %b_ptr135 = getelementptr i8, ptr %context, i64 396
  %b135 = load volatile float, ptr %b_ptr135, align 4
  %v135 = call float @llvm.experimental.constrained.fmul.f32(float %a135, float %b135, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  store volatile float %v135, ptr %out135, align 4
  %out136 = getelementptr i8, ptr %context, i64 608
  %v136 = call float asm sideeffect "", "=x,0,~{memory}"(float %sample_rate) strictfp
  store volatile float %v136, ptr %out136, align 4
  %out137 = getelementptr i8, ptr %context, i64 612
  %a_ptr137 = getelementptr i8, ptr %context, i64 388
  %a137 = load volatile float, ptr %a_ptr137, align 4
  %b_ptr137 = getelementptr i8, ptr %context, i64 608
  %b137 = load volatile float, ptr %b_ptr137, align 4
  %v137 = call float @llvm.experimental.constrained.fdiv.f32(float %a137, float %b137, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  store volatile float %v137, ptr %out137, align 4
  %out138 = getelementptr i8, ptr %context, i64 616
  %a_ptr138 = getelementptr i8, ptr %context, i64 400
  %a138 = load volatile float, ptr %a_ptr138, align 4
  %b_ptr138 = getelementptr i8, ptr %context, i64 612
  %b138 = load volatile float, ptr %b_ptr138, align 4
  %v138 = call float @llvm.experimental.constrained.fadd.f32(float %a138, float %b138, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  store volatile float %v138, ptr %out138, align 4
  %out139 = getelementptr i8, ptr %context, i64 620
  %literal139 = bitcast i32 1065353216 to float
  %v139 = call float asm sideeffect "", "=x,0,~{memory}"(float %literal139) strictfp
  store volatile float %v139, ptr %out139, align 4
  %out140 = getelementptr i8, ptr %context, i64 624
  %a_ptr140 = getelementptr i8, ptr %context, i64 616
  %a140 = load volatile float, ptr %a_ptr140, align 4
  %b_ptr140 = getelementptr i8, ptr %context, i64 620
  %b140 = load volatile float, ptr %b_ptr140, align 4
  %v140 = call i1 @llvm.experimental.constrained.fcmp.f32(float %a140, float %b140, metadata !"oge", metadata !"fpexcept.strict") strictfp
  %word140 = zext i1 %v140 to i32
  store volatile i32 %word140, ptr %out140, align 4
  %out141 = getelementptr i8, ptr %context, i64 628
  %literal141 = bitcast i32 1065353216 to float
  %v141 = call float asm sideeffect "", "=x,0,~{memory}"(float %literal141) strictfp
  store volatile float %v141, ptr %out141, align 4
  %out142 = getelementptr i8, ptr %context, i64 632
  %a_ptr142 = getelementptr i8, ptr %context, i64 616
  %a142 = load volatile float, ptr %a_ptr142, align 4
  %b_ptr142 = getelementptr i8, ptr %context, i64 628
  %b142 = load volatile float, ptr %b_ptr142, align 4
  %v142 = call float @llvm.experimental.constrained.fsub.f32(float %a142, float %b142, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  store volatile float %v142, ptr %out142, align 4
  %out143 = getelementptr i8, ptr %context, i64 636
  %c_ptr143 = getelementptr i8, ptr %context, i64 624
  %c_word143 = load volatile i32, ptr %c_ptr143, align 4
  %c143 = icmp ne i32 %c_word143, 0
  %a_ptr143 = getelementptr i8, ptr %context, i64 632
  %a143 = load volatile float, ptr %a_ptr143, align 4
  %b_ptr143 = getelementptr i8, ptr %context, i64 616
  %b143 = load volatile float, ptr %b_ptr143, align 4
  %v143 = select i1 %c143, float %a143, float %b143
  store volatile float %v143, ptr %out143, align 4
  %out144 = getelementptr i8, ptr %context, i64 640
  %v144 = or i32 0, 1
  store volatile i32 %v144, ptr %out144, align 4
  %out145 = getelementptr i8, ptr %context, i64 644
  %a_ptr145 = getelementptr i8, ptr %context, i64 404
  %a145 = load volatile i32, ptr %a_ptr145, align 4
  %b_ptr145 = getelementptr i8, ptr %context, i64 640
  %b145 = load volatile i32, ptr %b_ptr145, align 4
  %v145 = add i32 %a145, %b145
  store volatile i32 %v145, ptr %out145, align 4
  %out146 = getelementptr i8, ptr %context, i64 648
  %a_ptr146 = getelementptr i8, ptr %context, i64 380
  %a146 = load volatile float, ptr %a_ptr146, align 4
  %b_ptr146 = getelementptr i8, ptr %context, i64 384
  %b146 = load volatile float, ptr %b_ptr146, align 4
  %v146 = call i1 @llvm.experimental.constrained.fcmp.f32(float %a146, float %b146, metadata !"une", metadata !"fpexcept.strict") strictfp
  %word146 = zext i1 %v146 to i32
  store volatile i32 %word146, ptr %out146, align 4
  %out147 = getelementptr i8, ptr %context, i64 652
  %ptr147 = getelementptr i8, ptr %context, i64 16
  %v147 = load volatile float, ptr %ptr147, align 4
  store volatile float %v147, ptr %out147, align 4
  %out148 = getelementptr i8, ptr %context, i64 656
  %c_ptr148 = getelementptr i8, ptr %context, i64 416
  %c_word148 = load volatile i32, ptr %c_ptr148, align 4
  %c148 = icmp ne i32 %c_word148, 0
  %a_ptr148 = getelementptr i8, ptr %context, i64 652
  %a148 = load volatile float, ptr %a_ptr148, align 4
  %b_ptr148 = getelementptr i8, ptr %context, i64 636
  %b148 = load volatile float, ptr %b_ptr148, align 4
  %v148 = select i1 %c148, float %a148, float %b148
  store volatile float %v148, ptr %out148, align 4
  %out149 = getelementptr i8, ptr %context, i64 660
  %ptr149 = getelementptr i8, ptr %context, i64 20
  %v149 = load volatile i32, ptr %ptr149, align 4
  store volatile i32 %v149, ptr %out149, align 4
  %out150 = getelementptr i8, ptr %context, i64 664
  %c_ptr150 = getelementptr i8, ptr %context, i64 416
  %c_word150 = load volatile i32, ptr %c_ptr150, align 4
  %c150 = icmp ne i32 %c_word150, 0
  %a_ptr150 = getelementptr i8, ptr %context, i64 660
  %a150 = load volatile i32, ptr %a_ptr150, align 4
  %b_ptr150 = getelementptr i8, ptr %context, i64 644
  %b150 = load volatile i32, ptr %b_ptr150, align 4
  %v150 = select i1 %c150, i32 %a150, i32 %b150
  store volatile i32 %v150, ptr %out150, align 4
  %out151 = getelementptr i8, ptr %context, i64 668
  %ptr151 = getelementptr i8, ptr %context, i64 24
  %v151 = load volatile float, ptr %ptr151, align 4
  store volatile float %v151, ptr %out151, align 4
  %out152 = getelementptr i8, ptr %context, i64 672
  %c_ptr152 = getelementptr i8, ptr %context, i64 416
  %c_word152 = load volatile i32, ptr %c_ptr152, align 4
  %c152 = icmp ne i32 %c_word152, 0
  %a_ptr152 = getelementptr i8, ptr %context, i64 668
  %a152 = load volatile float, ptr %a_ptr152, align 4
  %b_ptr152 = getelementptr i8, ptr %context, i64 380
  %b152 = load volatile float, ptr %b_ptr152, align 4
  %v152 = select i1 %c152, float %a152, float %b152
  store volatile float %v152, ptr %out152, align 4
  %out153 = getelementptr i8, ptr %context, i64 676
  %ptr153 = getelementptr i8, ptr %context, i64 28
  %state_word153 = load volatile i32, ptr %ptr153, align 4
  %v153 = icmp ne i32 %state_word153, 0
  %word153 = zext i1 %v153 to i32
  store volatile i32 %word153, ptr %out153, align 4
  %out154 = getelementptr i8, ptr %context, i64 680
  %c_ptr154 = getelementptr i8, ptr %context, i64 416
  %c_word154 = load volatile i32, ptr %c_ptr154, align 4
  %c154 = icmp ne i32 %c_word154, 0
  %a_ptr154 = getelementptr i8, ptr %context, i64 676
  %a_word154 = load volatile i32, ptr %a_ptr154, align 4
  %a154 = icmp ne i32 %a_word154, 0
  %b_ptr154 = getelementptr i8, ptr %context, i64 648
  %b_word154 = load volatile i32, ptr %b_ptr154, align 4
  %b154 = icmp ne i32 %b_word154, 0
  %v154 = select i1 %c154, i1 %a154, i1 %b154
  %word154 = zext i1 %v154 to i32
  store volatile i32 %word154, ptr %out154, align 4
  %out155 = getelementptr i8, ptr %context, i64 684
  %a_ptr155 = getelementptr i8, ptr %context, i64 376
  %a155 = load volatile float, ptr %a_ptr155, align 4
  %b_ptr155 = getelementptr i8, ptr %context, i64 604
  %b155 = load volatile float, ptr %b_ptr155, align 4
  %v155 = call float @llvm.experimental.constrained.fadd.f32(float %a155, float %b155, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  store volatile float %v155, ptr %out155, align 4
  %out156 = getelementptr i8, ptr %context, i64 688
  %c_ptr156 = getelementptr i8, ptr %context, i64 416
  %c_word156 = load volatile i32, ptr %c_ptr156, align 4
  %c156 = icmp ne i32 %c_word156, 0
  %a_ptr156 = getelementptr i8, ptr %context, i64 376
  %a156 = load volatile float, ptr %a_ptr156, align 4
  %b_ptr156 = getelementptr i8, ptr %context, i64 684
  %b156 = load volatile float, ptr %b_ptr156, align 4
  %v156 = select i1 %c156, float %a156, float %b156
  store volatile float %v156, ptr %out156, align 4
  %out157 = getelementptr i8, ptr %context, i64 692
  %ptr157 = getelementptr i8, ptr %parameters, i64 32
  %v157 = load volatile float, ptr %ptr157, align 4
  store volatile float %v157, ptr %out157, align 4
  %out158 = getelementptr i8, ptr %context, i64 696
  %ptr158 = getelementptr i8, ptr %parameters, i64 36
  %v158 = load volatile float, ptr %ptr158, align 4
  store volatile float %v158, ptr %out158, align 4
  %out159 = getelementptr i8, ptr %context, i64 700
  %ptr159 = getelementptr i8, ptr %parameters, i64 40
  %v159 = load volatile float, ptr %ptr159, align 4
  store volatile float %v159, ptr %out159, align 4
  %out160 = getelementptr i8, ptr %context, i64 704
  %ptr160 = getelementptr i8, ptr %parameters, i64 44
  %v160 = load volatile float, ptr %ptr160, align 4
  store volatile float %v160, ptr %out160, align 4
  %out161 = getelementptr i8, ptr %context, i64 708
  %ptr161 = getelementptr i8, ptr %parameters, i64 64
  %v161 = load volatile float, ptr %ptr161, align 4
  store volatile float %v161, ptr %out161, align 4
  %out162 = getelementptr i8, ptr %context, i64 712
  %ptr162 = getelementptr i8, ptr %context, i64 32
  %v162 = load volatile float, ptr %ptr162, align 4
  store volatile float %v162, ptr %out162, align 4
  %out163 = getelementptr i8, ptr %context, i64 716
  %ptr163 = getelementptr i8, ptr %context, i64 36
  %v163 = load volatile i32, ptr %ptr163, align 4
  store volatile i32 %v163, ptr %out163, align 4
  %out164 = getelementptr i8, ptr %context, i64 720
  %ptr164 = getelementptr i8, ptr %context, i64 40
  %v164 = load volatile float, ptr %ptr164, align 4
  store volatile float %v164, ptr %out164, align 4
  %out165 = getelementptr i8, ptr %context, i64 724
  %ptr165 = getelementptr i8, ptr %context, i64 44
  %state_word165 = load volatile i32, ptr %ptr165, align 4
  %v165 = icmp ne i32 %state_word165, 0
  %word165 = zext i1 %v165 to i32
  store volatile i32 %word165, ptr %out165, align 4
  %out166 = getelementptr i8, ptr %context, i64 728
  %a_ptr166 = getelementptr i8, ptr %context, i64 692
  %a166 = load volatile float, ptr %a_ptr166, align 4
  %b_ptr166 = getelementptr i8, ptr %context, i64 696
  %b166 = load volatile float, ptr %b_ptr166, align 4
  %v166 = call i1 @llvm.experimental.constrained.fcmp.f32(float %a166, float %b166, metadata !"oeq", metadata !"fpexcept.strict") strictfp
  %word166 = zext i1 %v166 to i32
  store volatile i32 %word166, ptr %out166, align 4
  %out167 = getelementptr i8, ptr %context, i64 732
  %literal167 = bitcast i32 1262485504 to float
  %v167 = call float asm sideeffect "", "=x,0,~{memory}"(float %literal167) strictfp
  store volatile float %v167, ptr %out167, align 4
  %out168 = getelementptr i8, ptr %context, i64 736
  %a_ptr168 = getelementptr i8, ptr %context, i64 712
  %a168 = load volatile float, ptr %a_ptr168, align 4
  %b_ptr168 = getelementptr i8, ptr %context, i64 732
  %b168 = load volatile float, ptr %b_ptr168, align 4
  %v168 = call float @llvm.experimental.constrained.fadd.f32(float %a168, float %b168, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  store volatile float %v168, ptr %out168, align 4
  %out169 = getelementptr i8, ptr %context, i64 740
  %literal169 = bitcast i32 1262485504 to float
  %v169 = call float asm sideeffect "", "=x,0,~{memory}"(float %literal169) strictfp
  store volatile float %v169, ptr %out169, align 4
  %out170 = getelementptr i8, ptr %context, i64 744
  %a_ptr170 = getelementptr i8, ptr %context, i64 736
  %a170 = load volatile float, ptr %a_ptr170, align 4
  %b_ptr170 = getelementptr i8, ptr %context, i64 740
  %b170 = load volatile float, ptr %b_ptr170, align 4
  %v170 = call float @llvm.experimental.constrained.fsub.f32(float %a170, float %b170, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  store volatile float %v170, ptr %out170, align 4
  %out171 = getelementptr i8, ptr %context, i64 748
  %a_ptr171 = getelementptr i8, ptr %context, i64 712
  %a171 = load volatile float, ptr %a_ptr171, align 4
  %b_ptr171 = getelementptr i8, ptr %context, i64 744
  %b171 = load volatile float, ptr %b_ptr171, align 4
  %v171 = call float @llvm.experimental.constrained.fsub.f32(float %a171, float %b171, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  store volatile float %v171, ptr %out171, align 4
  %out172 = getelementptr i8, ptr %context, i64 752
  %literal172 = bitcast i32 1262485504 to float
  %v172 = call float asm sideeffect "", "=x,0,~{memory}"(float %literal172) strictfp
  store volatile float %v172, ptr %out172, align 4
  %out173 = getelementptr i8, ptr %context, i64 756
  %a_ptr173 = getelementptr i8, ptr %context, i64 748
  %a173 = load volatile float, ptr %a_ptr173, align 4
  %b_ptr173 = getelementptr i8, ptr %context, i64 752
  %b173 = load volatile float, ptr %b_ptr173, align 4
  %v173 = call float @llvm.experimental.constrained.fadd.f32(float %a173, float %b173, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  store volatile float %v173, ptr %out173, align 4
  %out174 = getelementptr i8, ptr %context, i64 760
  %literal174 = bitcast i32 1262485504 to float
  %v174 = call float asm sideeffect "", "=x,0,~{memory}"(float %literal174) strictfp
  store volatile float %v174, ptr %out174, align 4
  %out175 = getelementptr i8, ptr %context, i64 764
  %a_ptr175 = getelementptr i8, ptr %context, i64 756
  %a175 = load volatile float, ptr %a_ptr175, align 4
  %b_ptr175 = getelementptr i8, ptr %context, i64 760
  %b175 = load volatile float, ptr %b_ptr175, align 4
  %v175 = call float @llvm.experimental.constrained.fsub.f32(float %a175, float %b175, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  store volatile float %v175, ptr %out175, align 4
  %out176 = getelementptr i8, ptr %context, i64 768
  %a_ptr176 = getelementptr i8, ptr %context, i64 748
  %a176 = load volatile float, ptr %a_ptr176, align 4
  %b_ptr176 = getelementptr i8, ptr %context, i64 764
  %b176 = load volatile float, ptr %b_ptr176, align 4
  %v176 = call float @llvm.experimental.constrained.fsub.f32(float %a176, float %b176, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  store volatile float %v176, ptr %out176, align 4
  %out177 = getelementptr i8, ptr %context, i64 772
  %literal177 = bitcast i32 1056964608 to float
  %v177 = call float asm sideeffect "", "=x,0,~{memory}"(float %literal177) strictfp
  store volatile float %v177, ptr %out177, align 4
  %out178 = getelementptr i8, ptr %context, i64 776
  %a_ptr178 = getelementptr i8, ptr %context, i64 772
  %a178 = load volatile float, ptr %a_ptr178, align 4
  %b_ptr178 = getelementptr i8, ptr %context, i64 768
  %b178 = load volatile float, ptr %b_ptr178, align 4
  %v178 = call float @llvm.experimental.constrained.fsub.f32(float %a178, float %b178, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  store volatile float %v178, ptr %out178, align 4
  %out179 = getelementptr i8, ptr %context, i64 780
  %literal179 = bitcast i32 1056964608 to float
  %v179 = call float asm sideeffect "", "=x,0,~{memory}"(float %literal179) strictfp
  store volatile float %v179, ptr %out179, align 4
  %out180 = getelementptr i8, ptr %context, i64 784
  %a_ptr180 = getelementptr i8, ptr %context, i64 780
  %a180 = load volatile float, ptr %a_ptr180, align 4
  %bits180 = bitcast float %a180 to i32
  %neg180 = xor i32 %bits180, -2147483648
  %v180 = bitcast i32 %neg180 to float
  store volatile float %v180, ptr %out180, align 4
  %out181 = getelementptr i8, ptr %context, i64 788
  %a_ptr181 = getelementptr i8, ptr %context, i64 784
  %a181 = load volatile float, ptr %a_ptr181, align 4
  %b_ptr181 = getelementptr i8, ptr %context, i64 768
  %b181 = load volatile float, ptr %b_ptr181, align 4
  %v181 = call float @llvm.experimental.constrained.fsub.f32(float %a181, float %b181, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  store volatile float %v181, ptr %out181, align 4
  %out182 = getelementptr i8, ptr %context, i64 792
  %a_ptr182 = getelementptr i8, ptr %context, i64 776
  %a182 = load volatile float, ptr %a_ptr182, align 4
  %b_ptr182 = getelementptr i8, ptr %context, i64 768
  %b182 = load volatile float, ptr %b_ptr182, align 4
  %v182 = call i1 @llvm.experimental.constrained.fcmp.f32(float %a182, float %b182, metadata !"olt", metadata !"fpexcept.strict") strictfp
  %word182 = zext i1 %v182 to i32
  store volatile i32 %word182, ptr %out182, align 4
  %out183 = getelementptr i8, ptr %context, i64 796
  %a_ptr183 = getelementptr i8, ptr %context, i64 788
  %a183 = load volatile float, ptr %a_ptr183, align 4
  %b_ptr183 = getelementptr i8, ptr %context, i64 768
  %b183 = load volatile float, ptr %b_ptr183, align 4
  %v183 = call i1 @llvm.experimental.constrained.fcmp.f32(float %a183, float %b183, metadata !"ogt", metadata !"fpexcept.strict") strictfp
  %word183 = zext i1 %v183 to i32
  store volatile i32 %word183, ptr %out183, align 4
  %out184 = getelementptr i8, ptr %context, i64 800
  %c_ptr184 = getelementptr i8, ptr %context, i64 796
  %c_word184 = load volatile i32, ptr %c_ptr184, align 4
  %c184 = icmp ne i32 %c_word184, 0
  %a_ptr184 = getelementptr i8, ptr %context, i64 788
  %a184 = load volatile float, ptr %a_ptr184, align 4
  %b_ptr184 = getelementptr i8, ptr %context, i64 768
  %b184 = load volatile float, ptr %b_ptr184, align 4
  %v184 = select i1 %c184, float %a184, float %b184
  store volatile float %v184, ptr %out184, align 4
  %out185 = getelementptr i8, ptr %context, i64 804
  %c_ptr185 = getelementptr i8, ptr %context, i64 792
  %c_word185 = load volatile i32, ptr %c_ptr185, align 4
  %c185 = icmp ne i32 %c_word185, 0
  %a_ptr185 = getelementptr i8, ptr %context, i64 776
  %a185 = load volatile float, ptr %a_ptr185, align 4
  %b_ptr185 = getelementptr i8, ptr %context, i64 800
  %b185 = load volatile float, ptr %b_ptr185, align 4
  %v185 = select i1 %c185, float %a185, float %b185
  store volatile float %v185, ptr %out185, align 4
  %out186 = getelementptr i8, ptr %context, i64 808
  %a_ptr186 = getelementptr i8, ptr %context, i64 804
  %a186 = load volatile float, ptr %a_ptr186, align 4
  %b_ptr186 = getelementptr i8, ptr %context, i64 804
  %b186 = load volatile float, ptr %b_ptr186, align 4
  %v186 = call float @llvm.experimental.constrained.fmul.f32(float %a186, float %b186, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  store volatile float %v186, ptr %out186, align 4
  %out187 = getelementptr i8, ptr %context, i64 812
  %literal187 = bitcast i32 1086918619 to float
  %v187 = call float asm sideeffect "", "=x,0,~{memory}"(float %literal187) strictfp
  store volatile float %v187, ptr %out187, align 4
  %out188 = getelementptr i8, ptr %context, i64 816
  %a_ptr188 = getelementptr i8, ptr %context, i64 804
  %a188 = load volatile float, ptr %a_ptr188, align 4
  %b_ptr188 = getelementptr i8, ptr %context, i64 812
  %b188 = load volatile float, ptr %b_ptr188, align 4
  %v188 = call float @llvm.experimental.constrained.fmul.f32(float %a188, float %b188, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  store volatile float %v188, ptr %out188, align 4
  %out189 = getelementptr i8, ptr %context, i64 820
  %literal189 = bitcast i32 878679599 to float
  %v189 = call float asm sideeffect "", "=x,0,~{memory}"(float %literal189) strictfp
  store volatile float %v189, ptr %out189, align 4
  %out190 = getelementptr i8, ptr %context, i64 824
  %a_ptr190 = getelementptr i8, ptr %context, i64 820
  %a190 = load volatile float, ptr %a_ptr190, align 4
  %bits190 = bitcast float %a190 to i32
  %neg190 = xor i32 %bits190, -2147483648
  %v190 = bitcast i32 %neg190 to float
  store volatile float %v190, ptr %out190, align 4
  %out191 = getelementptr i8, ptr %context, i64 828
  %literal191 = bitcast i32 1109745121 to float
  %v191 = call float asm sideeffect "", "=x,0,~{memory}"(float %literal191) strictfp
  store volatile float %v191, ptr %out191, align 4
  %out192 = getelementptr i8, ptr %context, i64 832
  %a_ptr192 = getelementptr i8, ptr %context, i64 828
  %a192 = load volatile float, ptr %a_ptr192, align 4
  %bits192 = bitcast float %a192 to i32
  %neg192 = xor i32 %bits192, -2147483648
  %v192 = bitcast i32 %neg192 to float
  store volatile float %v192, ptr %out192, align 4
  %out193 = getelementptr i8, ptr %context, i64 836
  %literal193 = bitcast i32 1117992024 to float
  %v193 = call float asm sideeffect "", "=x,0,~{memory}"(float %literal193) strictfp
  store volatile float %v193, ptr %out193, align 4
  %out194 = getelementptr i8, ptr %context, i64 840
  %literal194 = bitcast i32 1117333093 to float
  %v194 = call float asm sideeffect "", "=x,0,~{memory}"(float %literal194) strictfp
  store volatile float %v194, ptr %out194, align 4
  %out195 = getelementptr i8, ptr %context, i64 844
  %a_ptr195 = getelementptr i8, ptr %context, i64 840
  %a195 = load volatile float, ptr %a_ptr195, align 4
  %bits195 = bitcast float %a195 to i32
  %neg195 = xor i32 %bits195, -2147483648
  %v195 = bitcast i32 %neg195 to float
  store volatile float %v195, ptr %out195, align 4
  %out196 = getelementptr i8, ptr %context, i64 848
  %literal196 = bitcast i32 1109317624 to float
  %v196 = call float asm sideeffect "", "=x,0,~{memory}"(float %literal196) strictfp
  store volatile float %v196, ptr %out196, align 4
  %out197 = getelementptr i8, ptr %context, i64 852
  %a_ptr197 = getelementptr i8, ptr %context, i64 808
  %a197 = load volatile float, ptr %a_ptr197, align 4
  %b_ptr197 = getelementptr i8, ptr %context, i64 848
  %b197 = load volatile float, ptr %b_ptr197, align 4
  %v197 = call float @llvm.experimental.constrained.fmul.f32(float %a197, float %b197, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  store volatile float %v197, ptr %out197, align 4
  %out198 = getelementptr i8, ptr %context, i64 856
  %a_ptr198 = getelementptr i8, ptr %context, i64 844
  %a198 = load volatile float, ptr %a_ptr198, align 4
  %b_ptr198 = getelementptr i8, ptr %context, i64 852
  %b198 = load volatile float, ptr %b_ptr198, align 4
  %v198 = call float @llvm.experimental.constrained.fadd.f32(float %a198, float %b198, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  store volatile float %v198, ptr %out198, align 4
  %out199 = getelementptr i8, ptr %context, i64 860
  %a_ptr199 = getelementptr i8, ptr %context, i64 808
  %a199 = load volatile float, ptr %a_ptr199, align 4
  %b_ptr199 = getelementptr i8, ptr %context, i64 856
  %b199 = load volatile float, ptr %b_ptr199, align 4
  %v199 = call float @llvm.experimental.constrained.fmul.f32(float %a199, float %b199, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  store volatile float %v199, ptr %out199, align 4
  %out200 = getelementptr i8, ptr %context, i64 864
  %a_ptr200 = getelementptr i8, ptr %context, i64 836
  %a200 = load volatile float, ptr %a_ptr200, align 4
  %b_ptr200 = getelementptr i8, ptr %context, i64 860
  %b200 = load volatile float, ptr %b_ptr200, align 4
  %v200 = call float @llvm.experimental.constrained.fadd.f32(float %a200, float %b200, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  store volatile float %v200, ptr %out200, align 4
  %out201 = getelementptr i8, ptr %context, i64 868
  %a_ptr201 = getelementptr i8, ptr %context, i64 808
  %a201 = load volatile float, ptr %a_ptr201, align 4
  %b_ptr201 = getelementptr i8, ptr %context, i64 864
  %b201 = load volatile float, ptr %b_ptr201, align 4
  %v201 = call float @llvm.experimental.constrained.fmul.f32(float %a201, float %b201, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  store volatile float %v201, ptr %out201, align 4
  %out202 = getelementptr i8, ptr %context, i64 872
  %a_ptr202 = getelementptr i8, ptr %context, i64 832
  %a202 = load volatile float, ptr %a_ptr202, align 4
  %b_ptr202 = getelementptr i8, ptr %context, i64 868
  %b202 = load volatile float, ptr %b_ptr202, align 4
  %v202 = call float @llvm.experimental.constrained.fadd.f32(float %a202, float %b202, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  store volatile float %v202, ptr %out202, align 4
  %out203 = getelementptr i8, ptr %context, i64 876
  %a_ptr203 = getelementptr i8, ptr %context, i64 808
  %a203 = load volatile float, ptr %a_ptr203, align 4
  %b_ptr203 = getelementptr i8, ptr %context, i64 872
  %b203 = load volatile float, ptr %b_ptr203, align 4
  %v203 = call float @llvm.experimental.constrained.fmul.f32(float %a203, float %b203, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  store volatile float %v203, ptr %out203, align 4
  %out204 = getelementptr i8, ptr %context, i64 880
  %a_ptr204 = getelementptr i8, ptr %context, i64 824
  %a204 = load volatile float, ptr %a_ptr204, align 4
  %b_ptr204 = getelementptr i8, ptr %context, i64 876
  %b204 = load volatile float, ptr %b_ptr204, align 4
  %v204 = call float @llvm.experimental.constrained.fadd.f32(float %a204, float %b204, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  store volatile float %v204, ptr %out204, align 4
  %out205 = getelementptr i8, ptr %context, i64 884
  %a_ptr205 = getelementptr i8, ptr %context, i64 804
  %a205 = load volatile float, ptr %a_ptr205, align 4
  %b_ptr205 = getelementptr i8, ptr %context, i64 880
  %b205 = load volatile float, ptr %b_ptr205, align 4
  %v205 = call float @llvm.experimental.constrained.fmul.f32(float %a205, float %b205, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  store volatile float %v205, ptr %out205, align 4
  %out206 = getelementptr i8, ptr %context, i64 888
  %a_ptr206 = getelementptr i8, ptr %context, i64 816
  %a206 = load volatile float, ptr %a_ptr206, align 4
  %b_ptr206 = getelementptr i8, ptr %context, i64 884
  %b206 = load volatile float, ptr %b_ptr206, align 4
  %v206 = call float @llvm.experimental.constrained.fadd.f32(float %a206, float %b206, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  store volatile float %v206, ptr %out206, align 4
  %out207 = getelementptr i8, ptr %context, i64 892
  %a_ptr207 = getelementptr i8, ptr %context, i64 888
  %a207 = load volatile float, ptr %a_ptr207, align 4
  %bits207 = bitcast float %a207 to i32
  %neg207 = xor i32 %bits207, -2147483648
  %v207 = bitcast i32 %neg207 to float
  store volatile float %v207, ptr %out207, align 4
  %out208 = getelementptr i8, ptr %context, i64 896
  %a_ptr208 = getelementptr i8, ptr %context, i64 888
  %a208 = load volatile float, ptr %a_ptr208, align 4
  %b_ptr208 = getelementptr i8, ptr %context, i64 892
  %b208 = load volatile float, ptr %b_ptr208, align 4
  %v208 = call i1 @llvm.experimental.constrained.fcmp.f32(float %a208, float %b208, metadata !"oeq", metadata !"fpexcept.strict") strictfp
  %word208 = zext i1 %v208 to i32
  store volatile i32 %word208, ptr %out208, align 4
  %out209 = getelementptr i8, ptr %context, i64 900
  %literal209 = bitcast i32 0 to float
  %v209 = call float asm sideeffect "", "=x,0,~{memory}"(float %literal209) strictfp
  store volatile float %v209, ptr %out209, align 4
  %out210 = getelementptr i8, ptr %context, i64 904
  %a_ptr210 = getelementptr i8, ptr %context, i64 712
  %a210 = load volatile float, ptr %a_ptr210, align 4
  %b_ptr210 = getelementptr i8, ptr %context, i64 900
  %b210 = load volatile float, ptr %b_ptr210, align 4
  %v210 = call float @llvm.experimental.constrained.fmul.f32(float %a210, float %b210, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  store volatile float %v210, ptr %out210, align 4
  %out211 = getelementptr i8, ptr %context, i64 908
  %c_ptr211 = getelementptr i8, ptr %context, i64 896
  %c_word211 = load volatile i32, ptr %c_ptr211, align 4
  %c211 = icmp ne i32 %c_word211, 0
  %a_ptr211 = getelementptr i8, ptr %context, i64 904
  %a211 = load volatile float, ptr %a_ptr211, align 4
  %b_ptr211 = getelementptr i8, ptr %context, i64 888
  %b211 = load volatile float, ptr %b_ptr211, align 4
  %v211 = select i1 %c211, float %a211, float %b211
  store volatile float %v211, ptr %out211, align 4
  %out212 = getelementptr i8, ptr %context, i64 912
  %a_ptr212 = getelementptr i8, ptr %context, i64 908
  %a212 = load volatile float, ptr %a_ptr212, align 4
  %b_ptr212 = getelementptr i8, ptr %context, i64 704
  %b212 = load volatile float, ptr %b_ptr212, align 4
  %v212 = call float @llvm.experimental.constrained.fmul.f32(float %a212, float %b212, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  store volatile float %v212, ptr %out212, align 4
  %out213 = getelementptr i8, ptr %context, i64 916
  %a_ptr213 = getelementptr i8, ptr %context, i64 912
  %a213 = load volatile float, ptr %a_ptr213, align 4
  %b_ptr213 = getelementptr i8, ptr %context, i64 708
  %b213 = load volatile float, ptr %b_ptr213, align 4
  %v213 = call float @llvm.experimental.constrained.fmul.f32(float %a213, float %b213, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  store volatile float %v213, ptr %out213, align 4
  %out214 = getelementptr i8, ptr %context, i64 920
  %v214 = call float asm sideeffect "", "=x,0,~{memory}"(float %sample_rate) strictfp
  store volatile float %v214, ptr %out214, align 4
  %out215 = getelementptr i8, ptr %context, i64 924
  %a_ptr215 = getelementptr i8, ptr %context, i64 700
  %a215 = load volatile float, ptr %a_ptr215, align 4
  %b_ptr215 = getelementptr i8, ptr %context, i64 920
  %b215 = load volatile float, ptr %b_ptr215, align 4
  %v215 = call float @llvm.experimental.constrained.fdiv.f32(float %a215, float %b215, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  store volatile float %v215, ptr %out215, align 4
  %out216 = getelementptr i8, ptr %context, i64 928
  %a_ptr216 = getelementptr i8, ptr %context, i64 712
  %a216 = load volatile float, ptr %a_ptr216, align 4
  %b_ptr216 = getelementptr i8, ptr %context, i64 924
  %b216 = load volatile float, ptr %b_ptr216, align 4
  %v216 = call float @llvm.experimental.constrained.fadd.f32(float %a216, float %b216, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  store volatile float %v216, ptr %out216, align 4
  %out217 = getelementptr i8, ptr %context, i64 932
  %literal217 = bitcast i32 1065353216 to float
  %v217 = call float asm sideeffect "", "=x,0,~{memory}"(float %literal217) strictfp
  store volatile float %v217, ptr %out217, align 4
  %out218 = getelementptr i8, ptr %context, i64 936
  %a_ptr218 = getelementptr i8, ptr %context, i64 928
  %a218 = load volatile float, ptr %a_ptr218, align 4
  %b_ptr218 = getelementptr i8, ptr %context, i64 932
  %b218 = load volatile float, ptr %b_ptr218, align 4
  %v218 = call i1 @llvm.experimental.constrained.fcmp.f32(float %a218, float %b218, metadata !"oge", metadata !"fpexcept.strict") strictfp
  %word218 = zext i1 %v218 to i32
  store volatile i32 %word218, ptr %out218, align 4
  %out219 = getelementptr i8, ptr %context, i64 940
  %literal219 = bitcast i32 1065353216 to float
  %v219 = call float asm sideeffect "", "=x,0,~{memory}"(float %literal219) strictfp
  store volatile float %v219, ptr %out219, align 4
  %out220 = getelementptr i8, ptr %context, i64 944
  %a_ptr220 = getelementptr i8, ptr %context, i64 928
  %a220 = load volatile float, ptr %a_ptr220, align 4
  %b_ptr220 = getelementptr i8, ptr %context, i64 940
  %b220 = load volatile float, ptr %b_ptr220, align 4
  %v220 = call float @llvm.experimental.constrained.fsub.f32(float %a220, float %b220, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  store volatile float %v220, ptr %out220, align 4
  %out221 = getelementptr i8, ptr %context, i64 948
  %c_ptr221 = getelementptr i8, ptr %context, i64 936
  %c_word221 = load volatile i32, ptr %c_ptr221, align 4
  %c221 = icmp ne i32 %c_word221, 0
  %a_ptr221 = getelementptr i8, ptr %context, i64 944
  %a221 = load volatile float, ptr %a_ptr221, align 4
  %b_ptr221 = getelementptr i8, ptr %context, i64 928
  %b221 = load volatile float, ptr %b_ptr221, align 4
  %v221 = select i1 %c221, float %a221, float %b221
  store volatile float %v221, ptr %out221, align 4
  %out222 = getelementptr i8, ptr %context, i64 952
  %v222 = or i32 0, 1
  store volatile i32 %v222, ptr %out222, align 4
  %out223 = getelementptr i8, ptr %context, i64 956
  %a_ptr223 = getelementptr i8, ptr %context, i64 716
  %a223 = load volatile i32, ptr %a_ptr223, align 4
  %b_ptr223 = getelementptr i8, ptr %context, i64 952
  %b223 = load volatile i32, ptr %b_ptr223, align 4
  %v223 = add i32 %a223, %b223
  store volatile i32 %v223, ptr %out223, align 4
  %out224 = getelementptr i8, ptr %context, i64 960
  %a_ptr224 = getelementptr i8, ptr %context, i64 692
  %a224 = load volatile float, ptr %a_ptr224, align 4
  %b_ptr224 = getelementptr i8, ptr %context, i64 696
  %b224 = load volatile float, ptr %b_ptr224, align 4
  %v224 = call i1 @llvm.experimental.constrained.fcmp.f32(float %a224, float %b224, metadata !"une", metadata !"fpexcept.strict") strictfp
  %word224 = zext i1 %v224 to i32
  store volatile i32 %word224, ptr %out224, align 4
  %out225 = getelementptr i8, ptr %context, i64 964
  %ptr225 = getelementptr i8, ptr %context, i64 32
  %v225 = load volatile float, ptr %ptr225, align 4
  store volatile float %v225, ptr %out225, align 4
  %out226 = getelementptr i8, ptr %context, i64 968
  %c_ptr226 = getelementptr i8, ptr %context, i64 728
  %c_word226 = load volatile i32, ptr %c_ptr226, align 4
  %c226 = icmp ne i32 %c_word226, 0
  %a_ptr226 = getelementptr i8, ptr %context, i64 964
  %a226 = load volatile float, ptr %a_ptr226, align 4
  %b_ptr226 = getelementptr i8, ptr %context, i64 948
  %b226 = load volatile float, ptr %b_ptr226, align 4
  %v226 = select i1 %c226, float %a226, float %b226
  store volatile float %v226, ptr %out226, align 4
  %out227 = getelementptr i8, ptr %context, i64 972
  %ptr227 = getelementptr i8, ptr %context, i64 36
  %v227 = load volatile i32, ptr %ptr227, align 4
  store volatile i32 %v227, ptr %out227, align 4
  %out228 = getelementptr i8, ptr %context, i64 976
  %c_ptr228 = getelementptr i8, ptr %context, i64 728
  %c_word228 = load volatile i32, ptr %c_ptr228, align 4
  %c228 = icmp ne i32 %c_word228, 0
  %a_ptr228 = getelementptr i8, ptr %context, i64 972
  %a228 = load volatile i32, ptr %a_ptr228, align 4
  %b_ptr228 = getelementptr i8, ptr %context, i64 956
  %b228 = load volatile i32, ptr %b_ptr228, align 4
  %v228 = select i1 %c228, i32 %a228, i32 %b228
  store volatile i32 %v228, ptr %out228, align 4
  %out229 = getelementptr i8, ptr %context, i64 980
  %ptr229 = getelementptr i8, ptr %context, i64 40
  %v229 = load volatile float, ptr %ptr229, align 4
  store volatile float %v229, ptr %out229, align 4
  %out230 = getelementptr i8, ptr %context, i64 984
  %c_ptr230 = getelementptr i8, ptr %context, i64 728
  %c_word230 = load volatile i32, ptr %c_ptr230, align 4
  %c230 = icmp ne i32 %c_word230, 0
  %a_ptr230 = getelementptr i8, ptr %context, i64 980
  %a230 = load volatile float, ptr %a_ptr230, align 4
  %b_ptr230 = getelementptr i8, ptr %context, i64 692
  %b230 = load volatile float, ptr %b_ptr230, align 4
  %v230 = select i1 %c230, float %a230, float %b230
  store volatile float %v230, ptr %out230, align 4
  %out231 = getelementptr i8, ptr %context, i64 988
  %ptr231 = getelementptr i8, ptr %context, i64 44
  %state_word231 = load volatile i32, ptr %ptr231, align 4
  %v231 = icmp ne i32 %state_word231, 0
  %word231 = zext i1 %v231 to i32
  store volatile i32 %word231, ptr %out231, align 4
  %out232 = getelementptr i8, ptr %context, i64 992
  %c_ptr232 = getelementptr i8, ptr %context, i64 728
  %c_word232 = load volatile i32, ptr %c_ptr232, align 4
  %c232 = icmp ne i32 %c_word232, 0
  %a_ptr232 = getelementptr i8, ptr %context, i64 988
  %a_word232 = load volatile i32, ptr %a_ptr232, align 4
  %a232 = icmp ne i32 %a_word232, 0
  %b_ptr232 = getelementptr i8, ptr %context, i64 960
  %b_word232 = load volatile i32, ptr %b_ptr232, align 4
  %b232 = icmp ne i32 %b_word232, 0
  %v232 = select i1 %c232, i1 %a232, i1 %b232
  %word232 = zext i1 %v232 to i32
  store volatile i32 %word232, ptr %out232, align 4
  %out233 = getelementptr i8, ptr %context, i64 996
  %a_ptr233 = getelementptr i8, ptr %context, i64 688
  %a233 = load volatile float, ptr %a_ptr233, align 4
  %b_ptr233 = getelementptr i8, ptr %context, i64 916
  %b233 = load volatile float, ptr %b_ptr233, align 4
  %v233 = call float @llvm.experimental.constrained.fadd.f32(float %a233, float %b233, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  store volatile float %v233, ptr %out233, align 4
  %out234 = getelementptr i8, ptr %context, i64 1000
  %c_ptr234 = getelementptr i8, ptr %context, i64 728
  %c_word234 = load volatile i32, ptr %c_ptr234, align 4
  %c234 = icmp ne i32 %c_word234, 0
  %a_ptr234 = getelementptr i8, ptr %context, i64 688
  %a234 = load volatile float, ptr %a_ptr234, align 4
  %b_ptr234 = getelementptr i8, ptr %context, i64 996
  %b234 = load volatile float, ptr %b_ptr234, align 4
  %v234 = select i1 %c234, float %a234, float %b234
  store volatile float %v234, ptr %out234, align 4
  %out235 = getelementptr i8, ptr %context, i64 1004
  %ptr235 = getelementptr i8, ptr %parameters, i64 48
  %v235 = load volatile float, ptr %ptr235, align 4
  store volatile float %v235, ptr %out235, align 4
  %out236 = getelementptr i8, ptr %context, i64 1008
  %ptr236 = getelementptr i8, ptr %parameters, i64 52
  %v236 = load volatile float, ptr %ptr236, align 4
  store volatile float %v236, ptr %out236, align 4
  %out237 = getelementptr i8, ptr %context, i64 1012
  %ptr237 = getelementptr i8, ptr %parameters, i64 56
  %v237 = load volatile float, ptr %ptr237, align 4
  store volatile float %v237, ptr %out237, align 4
  %out238 = getelementptr i8, ptr %context, i64 1016
  %ptr238 = getelementptr i8, ptr %parameters, i64 60
  %v238 = load volatile float, ptr %ptr238, align 4
  store volatile float %v238, ptr %out238, align 4
  %out239 = getelementptr i8, ptr %context, i64 1020
  %ptr239 = getelementptr i8, ptr %parameters, i64 64
  %v239 = load volatile float, ptr %ptr239, align 4
  store volatile float %v239, ptr %out239, align 4
  %out240 = getelementptr i8, ptr %context, i64 1024
  %ptr240 = getelementptr i8, ptr %context, i64 48
  %v240 = load volatile float, ptr %ptr240, align 4
  store volatile float %v240, ptr %out240, align 4
  %out241 = getelementptr i8, ptr %context, i64 1028
  %ptr241 = getelementptr i8, ptr %context, i64 52
  %v241 = load volatile i32, ptr %ptr241, align 4
  store volatile i32 %v241, ptr %out241, align 4
  %out242 = getelementptr i8, ptr %context, i64 1032
  %ptr242 = getelementptr i8, ptr %context, i64 56
  %v242 = load volatile float, ptr %ptr242, align 4
  store volatile float %v242, ptr %out242, align 4
  %out243 = getelementptr i8, ptr %context, i64 1036
  %ptr243 = getelementptr i8, ptr %context, i64 60
  %state_word243 = load volatile i32, ptr %ptr243, align 4
  %v243 = icmp ne i32 %state_word243, 0
  %word243 = zext i1 %v243 to i32
  store volatile i32 %word243, ptr %out243, align 4
  %out244 = getelementptr i8, ptr %context, i64 1040
  %a_ptr244 = getelementptr i8, ptr %context, i64 1004
  %a244 = load volatile float, ptr %a_ptr244, align 4
  %b_ptr244 = getelementptr i8, ptr %context, i64 1008
  %b244 = load volatile float, ptr %b_ptr244, align 4
  %v244 = call i1 @llvm.experimental.constrained.fcmp.f32(float %a244, float %b244, metadata !"oeq", metadata !"fpexcept.strict") strictfp
  %word244 = zext i1 %v244 to i32
  store volatile i32 %word244, ptr %out244, align 4
  %out245 = getelementptr i8, ptr %context, i64 1044
  %literal245 = bitcast i32 1262485504 to float
  %v245 = call float asm sideeffect "", "=x,0,~{memory}"(float %literal245) strictfp
  store volatile float %v245, ptr %out245, align 4
  %out246 = getelementptr i8, ptr %context, i64 1048
  %a_ptr246 = getelementptr i8, ptr %context, i64 1024
  %a246 = load volatile float, ptr %a_ptr246, align 4
  %b_ptr246 = getelementptr i8, ptr %context, i64 1044
  %b246 = load volatile float, ptr %b_ptr246, align 4
  %v246 = call float @llvm.experimental.constrained.fadd.f32(float %a246, float %b246, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  store volatile float %v246, ptr %out246, align 4
  %out247 = getelementptr i8, ptr %context, i64 1052
  %literal247 = bitcast i32 1262485504 to float
  %v247 = call float asm sideeffect "", "=x,0,~{memory}"(float %literal247) strictfp
  store volatile float %v247, ptr %out247, align 4
  %out248 = getelementptr i8, ptr %context, i64 1056
  %a_ptr248 = getelementptr i8, ptr %context, i64 1048
  %a248 = load volatile float, ptr %a_ptr248, align 4
  %b_ptr248 = getelementptr i8, ptr %context, i64 1052
  %b248 = load volatile float, ptr %b_ptr248, align 4
  %v248 = call float @llvm.experimental.constrained.fsub.f32(float %a248, float %b248, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  store volatile float %v248, ptr %out248, align 4
  %out249 = getelementptr i8, ptr %context, i64 1060
  %a_ptr249 = getelementptr i8, ptr %context, i64 1024
  %a249 = load volatile float, ptr %a_ptr249, align 4
  %b_ptr249 = getelementptr i8, ptr %context, i64 1056
  %b249 = load volatile float, ptr %b_ptr249, align 4
  %v249 = call float @llvm.experimental.constrained.fsub.f32(float %a249, float %b249, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  store volatile float %v249, ptr %out249, align 4
  %out250 = getelementptr i8, ptr %context, i64 1064
  %literal250 = bitcast i32 1262485504 to float
  %v250 = call float asm sideeffect "", "=x,0,~{memory}"(float %literal250) strictfp
  store volatile float %v250, ptr %out250, align 4
  %out251 = getelementptr i8, ptr %context, i64 1068
  %a_ptr251 = getelementptr i8, ptr %context, i64 1060
  %a251 = load volatile float, ptr %a_ptr251, align 4
  %b_ptr251 = getelementptr i8, ptr %context, i64 1064
  %b251 = load volatile float, ptr %b_ptr251, align 4
  %v251 = call float @llvm.experimental.constrained.fadd.f32(float %a251, float %b251, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  store volatile float %v251, ptr %out251, align 4
  %out252 = getelementptr i8, ptr %context, i64 1072
  %literal252 = bitcast i32 1262485504 to float
  %v252 = call float asm sideeffect "", "=x,0,~{memory}"(float %literal252) strictfp
  store volatile float %v252, ptr %out252, align 4
  %out253 = getelementptr i8, ptr %context, i64 1076
  %a_ptr253 = getelementptr i8, ptr %context, i64 1068
  %a253 = load volatile float, ptr %a_ptr253, align 4
  %b_ptr253 = getelementptr i8, ptr %context, i64 1072
  %b253 = load volatile float, ptr %b_ptr253, align 4
  %v253 = call float @llvm.experimental.constrained.fsub.f32(float %a253, float %b253, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  store volatile float %v253, ptr %out253, align 4
  %out254 = getelementptr i8, ptr %context, i64 1080
  %a_ptr254 = getelementptr i8, ptr %context, i64 1060
  %a254 = load volatile float, ptr %a_ptr254, align 4
  %b_ptr254 = getelementptr i8, ptr %context, i64 1076
  %b254 = load volatile float, ptr %b_ptr254, align 4
  %v254 = call float @llvm.experimental.constrained.fsub.f32(float %a254, float %b254, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  store volatile float %v254, ptr %out254, align 4
  %out255 = getelementptr i8, ptr %context, i64 1084
  %literal255 = bitcast i32 1056964608 to float
  %v255 = call float asm sideeffect "", "=x,0,~{memory}"(float %literal255) strictfp
  store volatile float %v255, ptr %out255, align 4
  %out256 = getelementptr i8, ptr %context, i64 1088
  %a_ptr256 = getelementptr i8, ptr %context, i64 1084
  %a256 = load volatile float, ptr %a_ptr256, align 4
  %b_ptr256 = getelementptr i8, ptr %context, i64 1080
  %b256 = load volatile float, ptr %b_ptr256, align 4
  %v256 = call float @llvm.experimental.constrained.fsub.f32(float %a256, float %b256, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  store volatile float %v256, ptr %out256, align 4
  %out257 = getelementptr i8, ptr %context, i64 1092
  %literal257 = bitcast i32 1056964608 to float
  %v257 = call float asm sideeffect "", "=x,0,~{memory}"(float %literal257) strictfp
  store volatile float %v257, ptr %out257, align 4
  %out258 = getelementptr i8, ptr %context, i64 1096
  %a_ptr258 = getelementptr i8, ptr %context, i64 1092
  %a258 = load volatile float, ptr %a_ptr258, align 4
  %bits258 = bitcast float %a258 to i32
  %neg258 = xor i32 %bits258, -2147483648
  %v258 = bitcast i32 %neg258 to float
  store volatile float %v258, ptr %out258, align 4
  %out259 = getelementptr i8, ptr %context, i64 1100
  %a_ptr259 = getelementptr i8, ptr %context, i64 1096
  %a259 = load volatile float, ptr %a_ptr259, align 4
  %b_ptr259 = getelementptr i8, ptr %context, i64 1080
  %b259 = load volatile float, ptr %b_ptr259, align 4
  %v259 = call float @llvm.experimental.constrained.fsub.f32(float %a259, float %b259, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  store volatile float %v259, ptr %out259, align 4
  %out260 = getelementptr i8, ptr %context, i64 1104
  %a_ptr260 = getelementptr i8, ptr %context, i64 1088
  %a260 = load volatile float, ptr %a_ptr260, align 4
  %b_ptr260 = getelementptr i8, ptr %context, i64 1080
  %b260 = load volatile float, ptr %b_ptr260, align 4
  %v260 = call i1 @llvm.experimental.constrained.fcmp.f32(float %a260, float %b260, metadata !"olt", metadata !"fpexcept.strict") strictfp
  %word260 = zext i1 %v260 to i32
  store volatile i32 %word260, ptr %out260, align 4
  %out261 = getelementptr i8, ptr %context, i64 1108
  %a_ptr261 = getelementptr i8, ptr %context, i64 1100
  %a261 = load volatile float, ptr %a_ptr261, align 4
  %b_ptr261 = getelementptr i8, ptr %context, i64 1080
  %b261 = load volatile float, ptr %b_ptr261, align 4
  %v261 = call i1 @llvm.experimental.constrained.fcmp.f32(float %a261, float %b261, metadata !"ogt", metadata !"fpexcept.strict") strictfp
  %word261 = zext i1 %v261 to i32
  store volatile i32 %word261, ptr %out261, align 4
  %out262 = getelementptr i8, ptr %context, i64 1112
  %c_ptr262 = getelementptr i8, ptr %context, i64 1108
  %c_word262 = load volatile i32, ptr %c_ptr262, align 4
  %c262 = icmp ne i32 %c_word262, 0
  %a_ptr262 = getelementptr i8, ptr %context, i64 1100
  %a262 = load volatile float, ptr %a_ptr262, align 4
  %b_ptr262 = getelementptr i8, ptr %context, i64 1080
  %b262 = load volatile float, ptr %b_ptr262, align 4
  %v262 = select i1 %c262, float %a262, float %b262
  store volatile float %v262, ptr %out262, align 4
  %out263 = getelementptr i8, ptr %context, i64 1116
  %c_ptr263 = getelementptr i8, ptr %context, i64 1104
  %c_word263 = load volatile i32, ptr %c_ptr263, align 4
  %c263 = icmp ne i32 %c_word263, 0
  %a_ptr263 = getelementptr i8, ptr %context, i64 1088
  %a263 = load volatile float, ptr %a_ptr263, align 4
  %b_ptr263 = getelementptr i8, ptr %context, i64 1112
  %b263 = load volatile float, ptr %b_ptr263, align 4
  %v263 = select i1 %c263, float %a263, float %b263
  store volatile float %v263, ptr %out263, align 4
  %out264 = getelementptr i8, ptr %context, i64 1120
  %a_ptr264 = getelementptr i8, ptr %context, i64 1116
  %a264 = load volatile float, ptr %a_ptr264, align 4
  %b_ptr264 = getelementptr i8, ptr %context, i64 1116
  %b264 = load volatile float, ptr %b_ptr264, align 4
  %v264 = call float @llvm.experimental.constrained.fmul.f32(float %a264, float %b264, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  store volatile float %v264, ptr %out264, align 4
  %out265 = getelementptr i8, ptr %context, i64 1124
  %literal265 = bitcast i32 1086918619 to float
  %v265 = call float asm sideeffect "", "=x,0,~{memory}"(float %literal265) strictfp
  store volatile float %v265, ptr %out265, align 4
  %out266 = getelementptr i8, ptr %context, i64 1128
  %a_ptr266 = getelementptr i8, ptr %context, i64 1116
  %a266 = load volatile float, ptr %a_ptr266, align 4
  %b_ptr266 = getelementptr i8, ptr %context, i64 1124
  %b266 = load volatile float, ptr %b_ptr266, align 4
  %v266 = call float @llvm.experimental.constrained.fmul.f32(float %a266, float %b266, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  store volatile float %v266, ptr %out266, align 4
  %out267 = getelementptr i8, ptr %context, i64 1132
  %literal267 = bitcast i32 878679599 to float
  %v267 = call float asm sideeffect "", "=x,0,~{memory}"(float %literal267) strictfp
  store volatile float %v267, ptr %out267, align 4
  %out268 = getelementptr i8, ptr %context, i64 1136
  %a_ptr268 = getelementptr i8, ptr %context, i64 1132
  %a268 = load volatile float, ptr %a_ptr268, align 4
  %bits268 = bitcast float %a268 to i32
  %neg268 = xor i32 %bits268, -2147483648
  %v268 = bitcast i32 %neg268 to float
  store volatile float %v268, ptr %out268, align 4
  %out269 = getelementptr i8, ptr %context, i64 1140
  %literal269 = bitcast i32 1109745121 to float
  %v269 = call float asm sideeffect "", "=x,0,~{memory}"(float %literal269) strictfp
  store volatile float %v269, ptr %out269, align 4
  %out270 = getelementptr i8, ptr %context, i64 1144
  %a_ptr270 = getelementptr i8, ptr %context, i64 1140
  %a270 = load volatile float, ptr %a_ptr270, align 4
  %bits270 = bitcast float %a270 to i32
  %neg270 = xor i32 %bits270, -2147483648
  %v270 = bitcast i32 %neg270 to float
  store volatile float %v270, ptr %out270, align 4
  %out271 = getelementptr i8, ptr %context, i64 1148
  %literal271 = bitcast i32 1117992024 to float
  %v271 = call float asm sideeffect "", "=x,0,~{memory}"(float %literal271) strictfp
  store volatile float %v271, ptr %out271, align 4
  %out272 = getelementptr i8, ptr %context, i64 1152
  %literal272 = bitcast i32 1117333093 to float
  %v272 = call float asm sideeffect "", "=x,0,~{memory}"(float %literal272) strictfp
  store volatile float %v272, ptr %out272, align 4
  %out273 = getelementptr i8, ptr %context, i64 1156
  %a_ptr273 = getelementptr i8, ptr %context, i64 1152
  %a273 = load volatile float, ptr %a_ptr273, align 4
  %bits273 = bitcast float %a273 to i32
  %neg273 = xor i32 %bits273, -2147483648
  %v273 = bitcast i32 %neg273 to float
  store volatile float %v273, ptr %out273, align 4
  %out274 = getelementptr i8, ptr %context, i64 1160
  %literal274 = bitcast i32 1109317624 to float
  %v274 = call float asm sideeffect "", "=x,0,~{memory}"(float %literal274) strictfp
  store volatile float %v274, ptr %out274, align 4
  %out275 = getelementptr i8, ptr %context, i64 1164
  %a_ptr275 = getelementptr i8, ptr %context, i64 1120
  %a275 = load volatile float, ptr %a_ptr275, align 4
  %b_ptr275 = getelementptr i8, ptr %context, i64 1160
  %b275 = load volatile float, ptr %b_ptr275, align 4
  %v275 = call float @llvm.experimental.constrained.fmul.f32(float %a275, float %b275, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  store volatile float %v275, ptr %out275, align 4
  %out276 = getelementptr i8, ptr %context, i64 1168
  %a_ptr276 = getelementptr i8, ptr %context, i64 1156
  %a276 = load volatile float, ptr %a_ptr276, align 4
  %b_ptr276 = getelementptr i8, ptr %context, i64 1164
  %b276 = load volatile float, ptr %b_ptr276, align 4
  %v276 = call float @llvm.experimental.constrained.fadd.f32(float %a276, float %b276, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  store volatile float %v276, ptr %out276, align 4
  %out277 = getelementptr i8, ptr %context, i64 1172
  %a_ptr277 = getelementptr i8, ptr %context, i64 1120
  %a277 = load volatile float, ptr %a_ptr277, align 4
  %b_ptr277 = getelementptr i8, ptr %context, i64 1168
  %b277 = load volatile float, ptr %b_ptr277, align 4
  %v277 = call float @llvm.experimental.constrained.fmul.f32(float %a277, float %b277, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  store volatile float %v277, ptr %out277, align 4
  %out278 = getelementptr i8, ptr %context, i64 1176
  %a_ptr278 = getelementptr i8, ptr %context, i64 1148
  %a278 = load volatile float, ptr %a_ptr278, align 4
  %b_ptr278 = getelementptr i8, ptr %context, i64 1172
  %b278 = load volatile float, ptr %b_ptr278, align 4
  %v278 = call float @llvm.experimental.constrained.fadd.f32(float %a278, float %b278, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  store volatile float %v278, ptr %out278, align 4
  %out279 = getelementptr i8, ptr %context, i64 1180
  %a_ptr279 = getelementptr i8, ptr %context, i64 1120
  %a279 = load volatile float, ptr %a_ptr279, align 4
  %b_ptr279 = getelementptr i8, ptr %context, i64 1176
  %b279 = load volatile float, ptr %b_ptr279, align 4
  %v279 = call float @llvm.experimental.constrained.fmul.f32(float %a279, float %b279, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  store volatile float %v279, ptr %out279, align 4
  %out280 = getelementptr i8, ptr %context, i64 1184
  %a_ptr280 = getelementptr i8, ptr %context, i64 1144
  %a280 = load volatile float, ptr %a_ptr280, align 4
  %b_ptr280 = getelementptr i8, ptr %context, i64 1180
  %b280 = load volatile float, ptr %b_ptr280, align 4
  %v280 = call float @llvm.experimental.constrained.fadd.f32(float %a280, float %b280, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  store volatile float %v280, ptr %out280, align 4
  %out281 = getelementptr i8, ptr %context, i64 1188
  %a_ptr281 = getelementptr i8, ptr %context, i64 1120
  %a281 = load volatile float, ptr %a_ptr281, align 4
  %b_ptr281 = getelementptr i8, ptr %context, i64 1184
  %b281 = load volatile float, ptr %b_ptr281, align 4
  %v281 = call float @llvm.experimental.constrained.fmul.f32(float %a281, float %b281, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  store volatile float %v281, ptr %out281, align 4
  %out282 = getelementptr i8, ptr %context, i64 1192
  %a_ptr282 = getelementptr i8, ptr %context, i64 1136
  %a282 = load volatile float, ptr %a_ptr282, align 4
  %b_ptr282 = getelementptr i8, ptr %context, i64 1188
  %b282 = load volatile float, ptr %b_ptr282, align 4
  %v282 = call float @llvm.experimental.constrained.fadd.f32(float %a282, float %b282, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  store volatile float %v282, ptr %out282, align 4
  %out283 = getelementptr i8, ptr %context, i64 1196
  %a_ptr283 = getelementptr i8, ptr %context, i64 1116
  %a283 = load volatile float, ptr %a_ptr283, align 4
  %b_ptr283 = getelementptr i8, ptr %context, i64 1192
  %b283 = load volatile float, ptr %b_ptr283, align 4
  %v283 = call float @llvm.experimental.constrained.fmul.f32(float %a283, float %b283, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  store volatile float %v283, ptr %out283, align 4
  %out284 = getelementptr i8, ptr %context, i64 1200
  %a_ptr284 = getelementptr i8, ptr %context, i64 1128
  %a284 = load volatile float, ptr %a_ptr284, align 4
  %b_ptr284 = getelementptr i8, ptr %context, i64 1196
  %b284 = load volatile float, ptr %b_ptr284, align 4
  %v284 = call float @llvm.experimental.constrained.fadd.f32(float %a284, float %b284, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  store volatile float %v284, ptr %out284, align 4
  %out285 = getelementptr i8, ptr %context, i64 1204
  %a_ptr285 = getelementptr i8, ptr %context, i64 1200
  %a285 = load volatile float, ptr %a_ptr285, align 4
  %bits285 = bitcast float %a285 to i32
  %neg285 = xor i32 %bits285, -2147483648
  %v285 = bitcast i32 %neg285 to float
  store volatile float %v285, ptr %out285, align 4
  %out286 = getelementptr i8, ptr %context, i64 1208
  %a_ptr286 = getelementptr i8, ptr %context, i64 1200
  %a286 = load volatile float, ptr %a_ptr286, align 4
  %b_ptr286 = getelementptr i8, ptr %context, i64 1204
  %b286 = load volatile float, ptr %b_ptr286, align 4
  %v286 = call i1 @llvm.experimental.constrained.fcmp.f32(float %a286, float %b286, metadata !"oeq", metadata !"fpexcept.strict") strictfp
  %word286 = zext i1 %v286 to i32
  store volatile i32 %word286, ptr %out286, align 4
  %out287 = getelementptr i8, ptr %context, i64 1212
  %literal287 = bitcast i32 0 to float
  %v287 = call float asm sideeffect "", "=x,0,~{memory}"(float %literal287) strictfp
  store volatile float %v287, ptr %out287, align 4
  %out288 = getelementptr i8, ptr %context, i64 1216
  %a_ptr288 = getelementptr i8, ptr %context, i64 1024
  %a288 = load volatile float, ptr %a_ptr288, align 4
  %b_ptr288 = getelementptr i8, ptr %context, i64 1212
  %b288 = load volatile float, ptr %b_ptr288, align 4
  %v288 = call float @llvm.experimental.constrained.fmul.f32(float %a288, float %b288, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  store volatile float %v288, ptr %out288, align 4
  %out289 = getelementptr i8, ptr %context, i64 1220
  %c_ptr289 = getelementptr i8, ptr %context, i64 1208
  %c_word289 = load volatile i32, ptr %c_ptr289, align 4
  %c289 = icmp ne i32 %c_word289, 0
  %a_ptr289 = getelementptr i8, ptr %context, i64 1216
  %a289 = load volatile float, ptr %a_ptr289, align 4
  %b_ptr289 = getelementptr i8, ptr %context, i64 1200
  %b289 = load volatile float, ptr %b_ptr289, align 4
  %v289 = select i1 %c289, float %a289, float %b289
  store volatile float %v289, ptr %out289, align 4
  %out290 = getelementptr i8, ptr %context, i64 1224
  %a_ptr290 = getelementptr i8, ptr %context, i64 1220
  %a290 = load volatile float, ptr %a_ptr290, align 4
  %b_ptr290 = getelementptr i8, ptr %context, i64 1016
  %b290 = load volatile float, ptr %b_ptr290, align 4
  %v290 = call float @llvm.experimental.constrained.fmul.f32(float %a290, float %b290, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  store volatile float %v290, ptr %out290, align 4
  %out291 = getelementptr i8, ptr %context, i64 1228
  %a_ptr291 = getelementptr i8, ptr %context, i64 1224
  %a291 = load volatile float, ptr %a_ptr291, align 4
  %b_ptr291 = getelementptr i8, ptr %context, i64 1020
  %b291 = load volatile float, ptr %b_ptr291, align 4
  %v291 = call float @llvm.experimental.constrained.fmul.f32(float %a291, float %b291, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  store volatile float %v291, ptr %out291, align 4
  %out292 = getelementptr i8, ptr %context, i64 1232
  %v292 = call float asm sideeffect "", "=x,0,~{memory}"(float %sample_rate) strictfp
  store volatile float %v292, ptr %out292, align 4
  %out293 = getelementptr i8, ptr %context, i64 1236
  %a_ptr293 = getelementptr i8, ptr %context, i64 1012
  %a293 = load volatile float, ptr %a_ptr293, align 4
  %b_ptr293 = getelementptr i8, ptr %context, i64 1232
  %b293 = load volatile float, ptr %b_ptr293, align 4
  %v293 = call float @llvm.experimental.constrained.fdiv.f32(float %a293, float %b293, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  store volatile float %v293, ptr %out293, align 4
  %out294 = getelementptr i8, ptr %context, i64 1240
  %a_ptr294 = getelementptr i8, ptr %context, i64 1024
  %a294 = load volatile float, ptr %a_ptr294, align 4
  %b_ptr294 = getelementptr i8, ptr %context, i64 1236
  %b294 = load volatile float, ptr %b_ptr294, align 4
  %v294 = call float @llvm.experimental.constrained.fadd.f32(float %a294, float %b294, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  store volatile float %v294, ptr %out294, align 4
  %out295 = getelementptr i8, ptr %context, i64 1244
  %literal295 = bitcast i32 1065353216 to float
  %v295 = call float asm sideeffect "", "=x,0,~{memory}"(float %literal295) strictfp
  store volatile float %v295, ptr %out295, align 4
  %out296 = getelementptr i8, ptr %context, i64 1248
  %a_ptr296 = getelementptr i8, ptr %context, i64 1240
  %a296 = load volatile float, ptr %a_ptr296, align 4
  %b_ptr296 = getelementptr i8, ptr %context, i64 1244
  %b296 = load volatile float, ptr %b_ptr296, align 4
  %v296 = call i1 @llvm.experimental.constrained.fcmp.f32(float %a296, float %b296, metadata !"oge", metadata !"fpexcept.strict") strictfp
  %word296 = zext i1 %v296 to i32
  store volatile i32 %word296, ptr %out296, align 4
  %out297 = getelementptr i8, ptr %context, i64 1252
  %literal297 = bitcast i32 1065353216 to float
  %v297 = call float asm sideeffect "", "=x,0,~{memory}"(float %literal297) strictfp
  store volatile float %v297, ptr %out297, align 4
  %out298 = getelementptr i8, ptr %context, i64 1256
  %a_ptr298 = getelementptr i8, ptr %context, i64 1240
  %a298 = load volatile float, ptr %a_ptr298, align 4
  %b_ptr298 = getelementptr i8, ptr %context, i64 1252
  %b298 = load volatile float, ptr %b_ptr298, align 4
  %v298 = call float @llvm.experimental.constrained.fsub.f32(float %a298, float %b298, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  store volatile float %v298, ptr %out298, align 4
  %out299 = getelementptr i8, ptr %context, i64 1260
  %c_ptr299 = getelementptr i8, ptr %context, i64 1248
  %c_word299 = load volatile i32, ptr %c_ptr299, align 4
  %c299 = icmp ne i32 %c_word299, 0
  %a_ptr299 = getelementptr i8, ptr %context, i64 1256
  %a299 = load volatile float, ptr %a_ptr299, align 4
  %b_ptr299 = getelementptr i8, ptr %context, i64 1240
  %b299 = load volatile float, ptr %b_ptr299, align 4
  %v299 = select i1 %c299, float %a299, float %b299
  store volatile float %v299, ptr %out299, align 4
  %out300 = getelementptr i8, ptr %context, i64 1264
  %v300 = or i32 0, 1
  store volatile i32 %v300, ptr %out300, align 4
  %out301 = getelementptr i8, ptr %context, i64 1268
  %a_ptr301 = getelementptr i8, ptr %context, i64 1028
  %a301 = load volatile i32, ptr %a_ptr301, align 4
  %b_ptr301 = getelementptr i8, ptr %context, i64 1264
  %b301 = load volatile i32, ptr %b_ptr301, align 4
  %v301 = add i32 %a301, %b301
  store volatile i32 %v301, ptr %out301, align 4
  %out302 = getelementptr i8, ptr %context, i64 1272
  %a_ptr302 = getelementptr i8, ptr %context, i64 1004
  %a302 = load volatile float, ptr %a_ptr302, align 4
  %b_ptr302 = getelementptr i8, ptr %context, i64 1008
  %b302 = load volatile float, ptr %b_ptr302, align 4
  %v302 = call i1 @llvm.experimental.constrained.fcmp.f32(float %a302, float %b302, metadata !"une", metadata !"fpexcept.strict") strictfp
  %word302 = zext i1 %v302 to i32
  store volatile i32 %word302, ptr %out302, align 4
  %out303 = getelementptr i8, ptr %context, i64 1276
  %ptr303 = getelementptr i8, ptr %context, i64 48
  %v303 = load volatile float, ptr %ptr303, align 4
  store volatile float %v303, ptr %out303, align 4
  %out304 = getelementptr i8, ptr %context, i64 1280
  %c_ptr304 = getelementptr i8, ptr %context, i64 1040
  %c_word304 = load volatile i32, ptr %c_ptr304, align 4
  %c304 = icmp ne i32 %c_word304, 0
  %a_ptr304 = getelementptr i8, ptr %context, i64 1276
  %a304 = load volatile float, ptr %a_ptr304, align 4
  %b_ptr304 = getelementptr i8, ptr %context, i64 1260
  %b304 = load volatile float, ptr %b_ptr304, align 4
  %v304 = select i1 %c304, float %a304, float %b304
  store volatile float %v304, ptr %out304, align 4
  %out305 = getelementptr i8, ptr %context, i64 1284
  %ptr305 = getelementptr i8, ptr %context, i64 52
  %v305 = load volatile i32, ptr %ptr305, align 4
  store volatile i32 %v305, ptr %out305, align 4
  %out306 = getelementptr i8, ptr %context, i64 1288
  %c_ptr306 = getelementptr i8, ptr %context, i64 1040
  %c_word306 = load volatile i32, ptr %c_ptr306, align 4
  %c306 = icmp ne i32 %c_word306, 0
  %a_ptr306 = getelementptr i8, ptr %context, i64 1284
  %a306 = load volatile i32, ptr %a_ptr306, align 4
  %b_ptr306 = getelementptr i8, ptr %context, i64 1268
  %b306 = load volatile i32, ptr %b_ptr306, align 4
  %v306 = select i1 %c306, i32 %a306, i32 %b306
  store volatile i32 %v306, ptr %out306, align 4
  %out307 = getelementptr i8, ptr %context, i64 1292
  %ptr307 = getelementptr i8, ptr %context, i64 56
  %v307 = load volatile float, ptr %ptr307, align 4
  store volatile float %v307, ptr %out307, align 4
  %out308 = getelementptr i8, ptr %context, i64 1296
  %c_ptr308 = getelementptr i8, ptr %context, i64 1040
  %c_word308 = load volatile i32, ptr %c_ptr308, align 4
  %c308 = icmp ne i32 %c_word308, 0
  %a_ptr308 = getelementptr i8, ptr %context, i64 1292
  %a308 = load volatile float, ptr %a_ptr308, align 4
  %b_ptr308 = getelementptr i8, ptr %context, i64 1004
  %b308 = load volatile float, ptr %b_ptr308, align 4
  %v308 = select i1 %c308, float %a308, float %b308
  store volatile float %v308, ptr %out308, align 4
  %out309 = getelementptr i8, ptr %context, i64 1300
  %ptr309 = getelementptr i8, ptr %context, i64 60
  %state_word309 = load volatile i32, ptr %ptr309, align 4
  %v309 = icmp ne i32 %state_word309, 0
  %word309 = zext i1 %v309 to i32
  store volatile i32 %word309, ptr %out309, align 4
  %out310 = getelementptr i8, ptr %context, i64 1304
  %c_ptr310 = getelementptr i8, ptr %context, i64 1040
  %c_word310 = load volatile i32, ptr %c_ptr310, align 4
  %c310 = icmp ne i32 %c_word310, 0
  %a_ptr310 = getelementptr i8, ptr %context, i64 1300
  %a_word310 = load volatile i32, ptr %a_ptr310, align 4
  %a310 = icmp ne i32 %a_word310, 0
  %b_ptr310 = getelementptr i8, ptr %context, i64 1272
  %b_word310 = load volatile i32, ptr %b_ptr310, align 4
  %b310 = icmp ne i32 %b_word310, 0
  %v310 = select i1 %c310, i1 %a310, i1 %b310
  %word310 = zext i1 %v310 to i32
  store volatile i32 %word310, ptr %out310, align 4
  %out311 = getelementptr i8, ptr %context, i64 1308
  %a_ptr311 = getelementptr i8, ptr %context, i64 1000
  %a311 = load volatile float, ptr %a_ptr311, align 4
  %b_ptr311 = getelementptr i8, ptr %context, i64 1228
  %b311 = load volatile float, ptr %b_ptr311, align 4
  %v311 = call float @llvm.experimental.constrained.fadd.f32(float %a311, float %b311, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  store volatile float %v311, ptr %out311, align 4
  %out312 = getelementptr i8, ptr %context, i64 1312
  %c_ptr312 = getelementptr i8, ptr %context, i64 1040
  %c_word312 = load volatile i32, ptr %c_ptr312, align 4
  %c312 = icmp ne i32 %c_word312, 0
  %a_ptr312 = getelementptr i8, ptr %context, i64 1000
  %a312 = load volatile float, ptr %a_ptr312, align 4
  %b_ptr312 = getelementptr i8, ptr %context, i64 1308
  %b312 = load volatile float, ptr %b_ptr312, align 4
  %v312 = select i1 %c312, float %a312, float %b312
  store volatile float %v312, ptr %out312, align 4
  %commit_src0 = getelementptr i8, ptr %context, i64 344
  %commit0 = load volatile float, ptr %commit_src0, align 4
  %commit_dst0 = getelementptr i8, ptr %context, i64 0
  store volatile float %commit0, ptr %commit_dst0, align 4
  %commit_src1 = getelementptr i8, ptr %context, i64 352
  %commit1 = load volatile i32, ptr %commit_src1, align 4
  %commit_dst1 = getelementptr i8, ptr %context, i64 4
  store volatile i32 %commit1, ptr %commit_dst1, align 4
  %commit_src2 = getelementptr i8, ptr %context, i64 360
  %commit2 = load volatile float, ptr %commit_src2, align 4
  %commit_dst2 = getelementptr i8, ptr %context, i64 8
  store volatile float %commit2, ptr %commit_dst2, align 4
  %commit_src3 = getelementptr i8, ptr %context, i64 368
  %commit3 = load volatile i32, ptr %commit_src3, align 4
  %commit_dst3 = getelementptr i8, ptr %context, i64 12
  store volatile i32 %commit3, ptr %commit_dst3, align 4
  %commit_src4 = getelementptr i8, ptr %context, i64 656
  %commit4 = load volatile float, ptr %commit_src4, align 4
  %commit_dst4 = getelementptr i8, ptr %context, i64 16
  store volatile float %commit4, ptr %commit_dst4, align 4
  %commit_src5 = getelementptr i8, ptr %context, i64 664
  %commit5 = load volatile i32, ptr %commit_src5, align 4
  %commit_dst5 = getelementptr i8, ptr %context, i64 20
  store volatile i32 %commit5, ptr %commit_dst5, align 4
  %commit_src6 = getelementptr i8, ptr %context, i64 672
  %commit6 = load volatile float, ptr %commit_src6, align 4
  %commit_dst6 = getelementptr i8, ptr %context, i64 24
  store volatile float %commit6, ptr %commit_dst6, align 4
  %commit_src7 = getelementptr i8, ptr %context, i64 680
  %commit7 = load volatile i32, ptr %commit_src7, align 4
  %commit_dst7 = getelementptr i8, ptr %context, i64 28
  store volatile i32 %commit7, ptr %commit_dst7, align 4
  %commit_src8 = getelementptr i8, ptr %context, i64 968
  %commit8 = load volatile float, ptr %commit_src8, align 4
  %commit_dst8 = getelementptr i8, ptr %context, i64 32
  store volatile float %commit8, ptr %commit_dst8, align 4
  %commit_src9 = getelementptr i8, ptr %context, i64 976
  %commit9 = load volatile i32, ptr %commit_src9, align 4
  %commit_dst9 = getelementptr i8, ptr %context, i64 36
  store volatile i32 %commit9, ptr %commit_dst9, align 4
  %commit_src10 = getelementptr i8, ptr %context, i64 984
  %commit10 = load volatile float, ptr %commit_src10, align 4
  %commit_dst10 = getelementptr i8, ptr %context, i64 40
  store volatile float %commit10, ptr %commit_dst10, align 4
  %commit_src11 = getelementptr i8, ptr %context, i64 992
  %commit11 = load volatile i32, ptr %commit_src11, align 4
  %commit_dst11 = getelementptr i8, ptr %context, i64 44
  store volatile i32 %commit11, ptr %commit_dst11, align 4
  %commit_src12 = getelementptr i8, ptr %context, i64 1280
  %commit12 = load volatile float, ptr %commit_src12, align 4
  %commit_dst12 = getelementptr i8, ptr %context, i64 48
  store volatile float %commit12, ptr %commit_dst12, align 4
  %commit_src13 = getelementptr i8, ptr %context, i64 1288
  %commit13 = load volatile i32, ptr %commit_src13, align 4
  %commit_dst13 = getelementptr i8, ptr %context, i64 52
  store volatile i32 %commit13, ptr %commit_dst13, align 4
  %commit_src14 = getelementptr i8, ptr %context, i64 1296
  %commit14 = load volatile float, ptr %commit_src14, align 4
  %commit_dst14 = getelementptr i8, ptr %context, i64 56
  store volatile float %commit14, ptr %commit_dst14, align 4
  %commit_src15 = getelementptr i8, ptr %context, i64 1304
  %commit15 = load volatile i32, ptr %commit_src15, align 4
  %commit_dst15 = getelementptr i8, ptr %context, i64 60
  store volatile i32 %commit15, ptr %commit_dst15, align 4
  %result_ptr = getelementptr i8, ptr %context, i64 1312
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
  %fpsaved = getelementptr i8, ptr %context, i64 1316
  %fpmode = getelementptr i8, ptr %context, i64 1320
  call void asm sideeffect "stmxcsr $0", "=*m,~{memory}"(ptr elementtype(i32) %fpsaved) strictfp
  store volatile i32 40896, ptr %fpmode, align 4
  call void asm sideeffect "ldmxcsr $0", "*m,~{memory}"(ptr elementtype(i32) %fpmode) strictfp
  %literal0 = bitcast i32 0 to float
  %v0 = call float asm sideeffect "", "=x,0,~{memory}"(float %literal0) strictfp
  %literal11 = bitcast i32 1262485504 to float
  %v11 = call float asm sideeffect "", "=x,0,~{memory}"(float %literal11) strictfp
  %literal13 = bitcast i32 1262485504 to float
  %v13 = call float asm sideeffect "", "=x,0,~{memory}"(float %literal13) strictfp
  %literal16 = bitcast i32 1262485504 to float
  %v16 = call float asm sideeffect "", "=x,0,~{memory}"(float %literal16) strictfp
  %literal18 = bitcast i32 1262485504 to float
  %v18 = call float asm sideeffect "", "=x,0,~{memory}"(float %literal18) strictfp
  %literal21 = bitcast i32 1056964608 to float
  %v21 = call float asm sideeffect "", "=x,0,~{memory}"(float %literal21) strictfp
  %literal23 = bitcast i32 1056964608 to float
  %v23 = call float asm sideeffect "", "=x,0,~{memory}"(float %literal23) strictfp
  %literal31 = bitcast i32 1086918619 to float
  %v31 = call float asm sideeffect "", "=x,0,~{memory}"(float %literal31) strictfp
  %literal33 = bitcast i32 878679599 to float
  %v33 = call float asm sideeffect "", "=x,0,~{memory}"(float %literal33) strictfp
  %literal35 = bitcast i32 1109745121 to float
  %v35 = call float asm sideeffect "", "=x,0,~{memory}"(float %literal35) strictfp
  %literal37 = bitcast i32 1117992024 to float
  %v37 = call float asm sideeffect "", "=x,0,~{memory}"(float %literal37) strictfp
  %literal38 = bitcast i32 1117333093 to float
  %v38 = call float asm sideeffect "", "=x,0,~{memory}"(float %literal38) strictfp
  %literal40 = bitcast i32 1109317624 to float
  %v40 = call float asm sideeffect "", "=x,0,~{memory}"(float %literal40) strictfp
  %literal53 = bitcast i32 0 to float
  %v53 = call float asm sideeffect "", "=x,0,~{memory}"(float %literal53) strictfp
  %literal61 = bitcast i32 1065353216 to float
  %v61 = call float asm sideeffect "", "=x,0,~{memory}"(float %literal61) strictfp
  %literal63 = bitcast i32 1065353216 to float
  %v63 = call float asm sideeffect "", "=x,0,~{memory}"(float %literal63) strictfp
  %literal89 = bitcast i32 1262485504 to float
  %v89 = call float asm sideeffect "", "=x,0,~{memory}"(float %literal89) strictfp
  %literal91 = bitcast i32 1262485504 to float
  %v91 = call float asm sideeffect "", "=x,0,~{memory}"(float %literal91) strictfp
  %literal94 = bitcast i32 1262485504 to float
  %v94 = call float asm sideeffect "", "=x,0,~{memory}"(float %literal94) strictfp
  %literal96 = bitcast i32 1262485504 to float
  %v96 = call float asm sideeffect "", "=x,0,~{memory}"(float %literal96) strictfp
  %literal99 = bitcast i32 1056964608 to float
  %v99 = call float asm sideeffect "", "=x,0,~{memory}"(float %literal99) strictfp
  %literal101 = bitcast i32 1056964608 to float
  %v101 = call float asm sideeffect "", "=x,0,~{memory}"(float %literal101) strictfp
  %literal109 = bitcast i32 1086918619 to float
  %v109 = call float asm sideeffect "", "=x,0,~{memory}"(float %literal109) strictfp
  %literal111 = bitcast i32 878679599 to float
  %v111 = call float asm sideeffect "", "=x,0,~{memory}"(float %literal111) strictfp
  %literal113 = bitcast i32 1109745121 to float
  %v113 = call float asm sideeffect "", "=x,0,~{memory}"(float %literal113) strictfp
  %literal115 = bitcast i32 1117992024 to float
  %v115 = call float asm sideeffect "", "=x,0,~{memory}"(float %literal115) strictfp
  %literal116 = bitcast i32 1117333093 to float
  %v116 = call float asm sideeffect "", "=x,0,~{memory}"(float %literal116) strictfp
  %literal118 = bitcast i32 1109317624 to float
  %v118 = call float asm sideeffect "", "=x,0,~{memory}"(float %literal118) strictfp
  %literal131 = bitcast i32 0 to float
  %v131 = call float asm sideeffect "", "=x,0,~{memory}"(float %literal131) strictfp
  %literal139 = bitcast i32 1065353216 to float
  %v139 = call float asm sideeffect "", "=x,0,~{memory}"(float %literal139) strictfp
  %literal141 = bitcast i32 1065353216 to float
  %v141 = call float asm sideeffect "", "=x,0,~{memory}"(float %literal141) strictfp
  %literal167 = bitcast i32 1262485504 to float
  %v167 = call float asm sideeffect "", "=x,0,~{memory}"(float %literal167) strictfp
  %literal169 = bitcast i32 1262485504 to float
  %v169 = call float asm sideeffect "", "=x,0,~{memory}"(float %literal169) strictfp
  %literal172 = bitcast i32 1262485504 to float
  %v172 = call float asm sideeffect "", "=x,0,~{memory}"(float %literal172) strictfp
  %literal174 = bitcast i32 1262485504 to float
  %v174 = call float asm sideeffect "", "=x,0,~{memory}"(float %literal174) strictfp
  %literal177 = bitcast i32 1056964608 to float
  %v177 = call float asm sideeffect "", "=x,0,~{memory}"(float %literal177) strictfp
  %literal179 = bitcast i32 1056964608 to float
  %v179 = call float asm sideeffect "", "=x,0,~{memory}"(float %literal179) strictfp
  %literal187 = bitcast i32 1086918619 to float
  %v187 = call float asm sideeffect "", "=x,0,~{memory}"(float %literal187) strictfp
  %literal189 = bitcast i32 878679599 to float
  %v189 = call float asm sideeffect "", "=x,0,~{memory}"(float %literal189) strictfp
  %literal191 = bitcast i32 1109745121 to float
  %v191 = call float asm sideeffect "", "=x,0,~{memory}"(float %literal191) strictfp
  %literal193 = bitcast i32 1117992024 to float
  %v193 = call float asm sideeffect "", "=x,0,~{memory}"(float %literal193) strictfp
  %literal194 = bitcast i32 1117333093 to float
  %v194 = call float asm sideeffect "", "=x,0,~{memory}"(float %literal194) strictfp
  %literal196 = bitcast i32 1109317624 to float
  %v196 = call float asm sideeffect "", "=x,0,~{memory}"(float %literal196) strictfp
  %literal209 = bitcast i32 0 to float
  %v209 = call float asm sideeffect "", "=x,0,~{memory}"(float %literal209) strictfp
  %literal217 = bitcast i32 1065353216 to float
  %v217 = call float asm sideeffect "", "=x,0,~{memory}"(float %literal217) strictfp
  %literal219 = bitcast i32 1065353216 to float
  %v219 = call float asm sideeffect "", "=x,0,~{memory}"(float %literal219) strictfp
  %literal245 = bitcast i32 1262485504 to float
  %v245 = call float asm sideeffect "", "=x,0,~{memory}"(float %literal245) strictfp
  %literal247 = bitcast i32 1262485504 to float
  %v247 = call float asm sideeffect "", "=x,0,~{memory}"(float %literal247) strictfp
  %literal250 = bitcast i32 1262485504 to float
  %v250 = call float asm sideeffect "", "=x,0,~{memory}"(float %literal250) strictfp
  %literal252 = bitcast i32 1262485504 to float
  %v252 = call float asm sideeffect "", "=x,0,~{memory}"(float %literal252) strictfp
  %literal255 = bitcast i32 1056964608 to float
  %v255 = call float asm sideeffect "", "=x,0,~{memory}"(float %literal255) strictfp
  %literal257 = bitcast i32 1056964608 to float
  %v257 = call float asm sideeffect "", "=x,0,~{memory}"(float %literal257) strictfp
  %literal265 = bitcast i32 1086918619 to float
  %v265 = call float asm sideeffect "", "=x,0,~{memory}"(float %literal265) strictfp
  %literal267 = bitcast i32 878679599 to float
  %v267 = call float asm sideeffect "", "=x,0,~{memory}"(float %literal267) strictfp
  %literal269 = bitcast i32 1109745121 to float
  %v269 = call float asm sideeffect "", "=x,0,~{memory}"(float %literal269) strictfp
  %literal271 = bitcast i32 1117992024 to float
  %v271 = call float asm sideeffect "", "=x,0,~{memory}"(float %literal271) strictfp
  %literal272 = bitcast i32 1117333093 to float
  %v272 = call float asm sideeffect "", "=x,0,~{memory}"(float %literal272) strictfp
  %literal274 = bitcast i32 1109317624 to float
  %v274 = call float asm sideeffect "", "=x,0,~{memory}"(float %literal274) strictfp
  %literal287 = bitcast i32 0 to float
  %v287 = call float asm sideeffect "", "=x,0,~{memory}"(float %literal287) strictfp
  %literal295 = bitcast i32 1065353216 to float
  %v295 = call float asm sideeffect "", "=x,0,~{memory}"(float %literal295) strictfp
  %literal297 = bitcast i32 1065353216 to float
  %v297 = call float asm sideeffect "", "=x,0,~{memory}"(float %literal297) strictfp
  br label %loop
loop:
  %frame = phi i64 [ 0, %setup ], [ %next, %loop ]
  %ptr1 = getelementptr i8, ptr %parameters, i64 0
  %v1 = load volatile float, ptr %ptr1, align 4
  %ptr2 = getelementptr i8, ptr %parameters, i64 4
  %v2 = load volatile float, ptr %ptr2, align 4
  %ptr3 = getelementptr i8, ptr %parameters, i64 8
  %v3 = load volatile float, ptr %ptr3, align 4
  %ptr4 = getelementptr i8, ptr %parameters, i64 12
  %v4 = load volatile float, ptr %ptr4, align 4
  %ptr5 = getelementptr i8, ptr %parameters, i64 64
  %v5 = load volatile float, ptr %ptr5, align 4
  %ptr6 = getelementptr i8, ptr %context, i64 0
  %v6 = load volatile float, ptr %ptr6, align 4
  %ptr7 = getelementptr i8, ptr %context, i64 4
  %v7 = load volatile i32, ptr %ptr7, align 4
  %ptr8 = getelementptr i8, ptr %context, i64 8
  %v8 = load volatile float, ptr %ptr8, align 4
  %ptr9 = getelementptr i8, ptr %context, i64 12
  %state_word9 = load volatile i32, ptr %ptr9, align 4
  %v9 = icmp ne i32 %state_word9, 0
  %v10 = call i1 @llvm.experimental.constrained.fcmp.f32(float %v1, float %v2, metadata !"oeq", metadata !"fpexcept.strict") strictfp
  %v12 = call float @llvm.experimental.constrained.fadd.f32(float %v6, float %v11, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  %v14 = call float @llvm.experimental.constrained.fsub.f32(float %v12, float %v13, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  %v15 = call float @llvm.experimental.constrained.fsub.f32(float %v6, float %v14, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  %v17 = call float @llvm.experimental.constrained.fadd.f32(float %v15, float %v16, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  %v19 = call float @llvm.experimental.constrained.fsub.f32(float %v17, float %v18, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  %v20 = call float @llvm.experimental.constrained.fsub.f32(float %v15, float %v19, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  %v22 = call float @llvm.experimental.constrained.fsub.f32(float %v21, float %v20, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  %bits24 = bitcast float %v23 to i32
  %neg24 = xor i32 %bits24, -2147483648
  %v24 = bitcast i32 %neg24 to float
  %v25 = call float @llvm.experimental.constrained.fsub.f32(float %v24, float %v20, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  %v26 = call i1 @llvm.experimental.constrained.fcmp.f32(float %v22, float %v20, metadata !"olt", metadata !"fpexcept.strict") strictfp
  %v27 = call i1 @llvm.experimental.constrained.fcmp.f32(float %v25, float %v20, metadata !"ogt", metadata !"fpexcept.strict") strictfp
  %v28 = select i1 %v27, float %v25, float %v20
  %v29 = select i1 %v26, float %v22, float %v28
  %v30 = call float @llvm.experimental.constrained.fmul.f32(float %v29, float %v29, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  %v32 = call float @llvm.experimental.constrained.fmul.f32(float %v29, float %v31, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  %bits34 = bitcast float %v33 to i32
  %neg34 = xor i32 %bits34, -2147483648
  %v34 = bitcast i32 %neg34 to float
  %bits36 = bitcast float %v35 to i32
  %neg36 = xor i32 %bits36, -2147483648
  %v36 = bitcast i32 %neg36 to float
  %bits39 = bitcast float %v38 to i32
  %neg39 = xor i32 %bits39, -2147483648
  %v39 = bitcast i32 %neg39 to float
  %v41 = call float @llvm.experimental.constrained.fmul.f32(float %v30, float %v40, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  %v42 = call float @llvm.experimental.constrained.fadd.f32(float %v39, float %v41, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  %v43 = call float @llvm.experimental.constrained.fmul.f32(float %v30, float %v42, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  %v44 = call float @llvm.experimental.constrained.fadd.f32(float %v37, float %v43, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  %v45 = call float @llvm.experimental.constrained.fmul.f32(float %v30, float %v44, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  %v46 = call float @llvm.experimental.constrained.fadd.f32(float %v36, float %v45, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  %v47 = call float @llvm.experimental.constrained.fmul.f32(float %v30, float %v46, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  %v48 = call float @llvm.experimental.constrained.fadd.f32(float %v34, float %v47, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  %v49 = call float @llvm.experimental.constrained.fmul.f32(float %v29, float %v48, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  %v50 = call float @llvm.experimental.constrained.fadd.f32(float %v32, float %v49, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  %bits51 = bitcast float %v50 to i32
  %neg51 = xor i32 %bits51, -2147483648
  %v51 = bitcast i32 %neg51 to float
  %v52 = call i1 @llvm.experimental.constrained.fcmp.f32(float %v50, float %v51, metadata !"oeq", metadata !"fpexcept.strict") strictfp
  %v54 = call float @llvm.experimental.constrained.fmul.f32(float %v6, float %v53, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  %v55 = select i1 %v52, float %v54, float %v50
  %v56 = call float @llvm.experimental.constrained.fmul.f32(float %v55, float %v4, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  %v57 = call float @llvm.experimental.constrained.fmul.f32(float %v56, float %v5, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  %v59 = call float @llvm.experimental.constrained.fdiv.f32(float %v3, float %rate, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  %v60 = call float @llvm.experimental.constrained.fadd.f32(float %v6, float %v59, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  %v62 = call i1 @llvm.experimental.constrained.fcmp.f32(float %v60, float %v61, metadata !"oge", metadata !"fpexcept.strict") strictfp
  %v64 = call float @llvm.experimental.constrained.fsub.f32(float %v60, float %v63, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  %v65 = select i1 %v62, float %v64, float %v60
  %v67 = add i32 %v7, 1
  %v68 = call i1 @llvm.experimental.constrained.fcmp.f32(float %v1, float %v2, metadata !"une", metadata !"fpexcept.strict") strictfp
  %ptr69 = getelementptr i8, ptr %context, i64 0
  %v69 = load volatile float, ptr %ptr69, align 4
  %v70 = select i1 %v10, float %v69, float %v65
  %ptr71 = getelementptr i8, ptr %context, i64 4
  %v71 = load volatile i32, ptr %ptr71, align 4
  %v72 = select i1 %v10, i32 %v71, i32 %v67
  %ptr73 = getelementptr i8, ptr %context, i64 8
  %v73 = load volatile float, ptr %ptr73, align 4
  %v74 = select i1 %v10, float %v73, float %v1
  %ptr75 = getelementptr i8, ptr %context, i64 12
  %state_word75 = load volatile i32, ptr %ptr75, align 4
  %v75 = icmp ne i32 %state_word75, 0
  %v76 = select i1 %v10, i1 %v75, i1 %v68
  %v77 = call float @llvm.experimental.constrained.fadd.f32(float %v0, float %v57, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  %v78 = select i1 %v10, float %v0, float %v77
  %ptr79 = getelementptr i8, ptr %parameters, i64 16
  %v79 = load volatile float, ptr %ptr79, align 4
  %ptr80 = getelementptr i8, ptr %parameters, i64 20
  %v80 = load volatile float, ptr %ptr80, align 4
  %ptr81 = getelementptr i8, ptr %parameters, i64 24
  %v81 = load volatile float, ptr %ptr81, align 4
  %ptr82 = getelementptr i8, ptr %parameters, i64 28
  %v82 = load volatile float, ptr %ptr82, align 4
  %ptr83 = getelementptr i8, ptr %parameters, i64 64
  %v83 = load volatile float, ptr %ptr83, align 4
  %ptr84 = getelementptr i8, ptr %context, i64 16
  %v84 = load volatile float, ptr %ptr84, align 4
  %ptr85 = getelementptr i8, ptr %context, i64 20
  %v85 = load volatile i32, ptr %ptr85, align 4
  %ptr86 = getelementptr i8, ptr %context, i64 24
  %v86 = load volatile float, ptr %ptr86, align 4
  %ptr87 = getelementptr i8, ptr %context, i64 28
  %state_word87 = load volatile i32, ptr %ptr87, align 4
  %v87 = icmp ne i32 %state_word87, 0
  %v88 = call i1 @llvm.experimental.constrained.fcmp.f32(float %v79, float %v80, metadata !"oeq", metadata !"fpexcept.strict") strictfp
  %v90 = call float @llvm.experimental.constrained.fadd.f32(float %v84, float %v89, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  %v92 = call float @llvm.experimental.constrained.fsub.f32(float %v90, float %v91, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  %v93 = call float @llvm.experimental.constrained.fsub.f32(float %v84, float %v92, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  %v95 = call float @llvm.experimental.constrained.fadd.f32(float %v93, float %v94, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  %v97 = call float @llvm.experimental.constrained.fsub.f32(float %v95, float %v96, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  %v98 = call float @llvm.experimental.constrained.fsub.f32(float %v93, float %v97, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  %v100 = call float @llvm.experimental.constrained.fsub.f32(float %v99, float %v98, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  %bits102 = bitcast float %v101 to i32
  %neg102 = xor i32 %bits102, -2147483648
  %v102 = bitcast i32 %neg102 to float
  %v103 = call float @llvm.experimental.constrained.fsub.f32(float %v102, float %v98, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  %v104 = call i1 @llvm.experimental.constrained.fcmp.f32(float %v100, float %v98, metadata !"olt", metadata !"fpexcept.strict") strictfp
  %v105 = call i1 @llvm.experimental.constrained.fcmp.f32(float %v103, float %v98, metadata !"ogt", metadata !"fpexcept.strict") strictfp
  %v106 = select i1 %v105, float %v103, float %v98
  %v107 = select i1 %v104, float %v100, float %v106
  %v108 = call float @llvm.experimental.constrained.fmul.f32(float %v107, float %v107, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  %v110 = call float @llvm.experimental.constrained.fmul.f32(float %v107, float %v109, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  %bits112 = bitcast float %v111 to i32
  %neg112 = xor i32 %bits112, -2147483648
  %v112 = bitcast i32 %neg112 to float
  %bits114 = bitcast float %v113 to i32
  %neg114 = xor i32 %bits114, -2147483648
  %v114 = bitcast i32 %neg114 to float
  %bits117 = bitcast float %v116 to i32
  %neg117 = xor i32 %bits117, -2147483648
  %v117 = bitcast i32 %neg117 to float
  %v119 = call float @llvm.experimental.constrained.fmul.f32(float %v108, float %v118, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  %v120 = call float @llvm.experimental.constrained.fadd.f32(float %v117, float %v119, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  %v121 = call float @llvm.experimental.constrained.fmul.f32(float %v108, float %v120, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  %v122 = call float @llvm.experimental.constrained.fadd.f32(float %v115, float %v121, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  %v123 = call float @llvm.experimental.constrained.fmul.f32(float %v108, float %v122, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  %v124 = call float @llvm.experimental.constrained.fadd.f32(float %v114, float %v123, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  %v125 = call float @llvm.experimental.constrained.fmul.f32(float %v108, float %v124, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  %v126 = call float @llvm.experimental.constrained.fadd.f32(float %v112, float %v125, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  %v127 = call float @llvm.experimental.constrained.fmul.f32(float %v107, float %v126, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  %v128 = call float @llvm.experimental.constrained.fadd.f32(float %v110, float %v127, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  %bits129 = bitcast float %v128 to i32
  %neg129 = xor i32 %bits129, -2147483648
  %v129 = bitcast i32 %neg129 to float
  %v130 = call i1 @llvm.experimental.constrained.fcmp.f32(float %v128, float %v129, metadata !"oeq", metadata !"fpexcept.strict") strictfp
  %v132 = call float @llvm.experimental.constrained.fmul.f32(float %v84, float %v131, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  %v133 = select i1 %v130, float %v132, float %v128
  %v134 = call float @llvm.experimental.constrained.fmul.f32(float %v133, float %v82, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  %v135 = call float @llvm.experimental.constrained.fmul.f32(float %v134, float %v83, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  %v137 = call float @llvm.experimental.constrained.fdiv.f32(float %v81, float %rate, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  %v138 = call float @llvm.experimental.constrained.fadd.f32(float %v84, float %v137, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  %v140 = call i1 @llvm.experimental.constrained.fcmp.f32(float %v138, float %v139, metadata !"oge", metadata !"fpexcept.strict") strictfp
  %v142 = call float @llvm.experimental.constrained.fsub.f32(float %v138, float %v141, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  %v143 = select i1 %v140, float %v142, float %v138
  %v145 = add i32 %v85, 1
  %v146 = call i1 @llvm.experimental.constrained.fcmp.f32(float %v79, float %v80, metadata !"une", metadata !"fpexcept.strict") strictfp
  %ptr147 = getelementptr i8, ptr %context, i64 16
  %v147 = load volatile float, ptr %ptr147, align 4
  %v148 = select i1 %v88, float %v147, float %v143
  %ptr149 = getelementptr i8, ptr %context, i64 20
  %v149 = load volatile i32, ptr %ptr149, align 4
  %v150 = select i1 %v88, i32 %v149, i32 %v145
  %ptr151 = getelementptr i8, ptr %context, i64 24
  %v151 = load volatile float, ptr %ptr151, align 4
  %v152 = select i1 %v88, float %v151, float %v79
  %ptr153 = getelementptr i8, ptr %context, i64 28
  %state_word153 = load volatile i32, ptr %ptr153, align 4
  %v153 = icmp ne i32 %state_word153, 0
  %v154 = select i1 %v88, i1 %v153, i1 %v146
  %v155 = call float @llvm.experimental.constrained.fadd.f32(float %v78, float %v135, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  %v156 = select i1 %v88, float %v78, float %v155
  %ptr157 = getelementptr i8, ptr %parameters, i64 32
  %v157 = load volatile float, ptr %ptr157, align 4
  %ptr158 = getelementptr i8, ptr %parameters, i64 36
  %v158 = load volatile float, ptr %ptr158, align 4
  %ptr159 = getelementptr i8, ptr %parameters, i64 40
  %v159 = load volatile float, ptr %ptr159, align 4
  %ptr160 = getelementptr i8, ptr %parameters, i64 44
  %v160 = load volatile float, ptr %ptr160, align 4
  %ptr161 = getelementptr i8, ptr %parameters, i64 64
  %v161 = load volatile float, ptr %ptr161, align 4
  %ptr162 = getelementptr i8, ptr %context, i64 32
  %v162 = load volatile float, ptr %ptr162, align 4
  %ptr163 = getelementptr i8, ptr %context, i64 36
  %v163 = load volatile i32, ptr %ptr163, align 4
  %ptr164 = getelementptr i8, ptr %context, i64 40
  %v164 = load volatile float, ptr %ptr164, align 4
  %ptr165 = getelementptr i8, ptr %context, i64 44
  %state_word165 = load volatile i32, ptr %ptr165, align 4
  %v165 = icmp ne i32 %state_word165, 0
  %v166 = call i1 @llvm.experimental.constrained.fcmp.f32(float %v157, float %v158, metadata !"oeq", metadata !"fpexcept.strict") strictfp
  %v168 = call float @llvm.experimental.constrained.fadd.f32(float %v162, float %v167, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  %v170 = call float @llvm.experimental.constrained.fsub.f32(float %v168, float %v169, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  %v171 = call float @llvm.experimental.constrained.fsub.f32(float %v162, float %v170, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  %v173 = call float @llvm.experimental.constrained.fadd.f32(float %v171, float %v172, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  %v175 = call float @llvm.experimental.constrained.fsub.f32(float %v173, float %v174, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  %v176 = call float @llvm.experimental.constrained.fsub.f32(float %v171, float %v175, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  %v178 = call float @llvm.experimental.constrained.fsub.f32(float %v177, float %v176, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  %bits180 = bitcast float %v179 to i32
  %neg180 = xor i32 %bits180, -2147483648
  %v180 = bitcast i32 %neg180 to float
  %v181 = call float @llvm.experimental.constrained.fsub.f32(float %v180, float %v176, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  %v182 = call i1 @llvm.experimental.constrained.fcmp.f32(float %v178, float %v176, metadata !"olt", metadata !"fpexcept.strict") strictfp
  %v183 = call i1 @llvm.experimental.constrained.fcmp.f32(float %v181, float %v176, metadata !"ogt", metadata !"fpexcept.strict") strictfp
  %v184 = select i1 %v183, float %v181, float %v176
  %v185 = select i1 %v182, float %v178, float %v184
  %v186 = call float @llvm.experimental.constrained.fmul.f32(float %v185, float %v185, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  %v188 = call float @llvm.experimental.constrained.fmul.f32(float %v185, float %v187, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  %bits190 = bitcast float %v189 to i32
  %neg190 = xor i32 %bits190, -2147483648
  %v190 = bitcast i32 %neg190 to float
  %bits192 = bitcast float %v191 to i32
  %neg192 = xor i32 %bits192, -2147483648
  %v192 = bitcast i32 %neg192 to float
  %bits195 = bitcast float %v194 to i32
  %neg195 = xor i32 %bits195, -2147483648
  %v195 = bitcast i32 %neg195 to float
  %v197 = call float @llvm.experimental.constrained.fmul.f32(float %v186, float %v196, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  %v198 = call float @llvm.experimental.constrained.fadd.f32(float %v195, float %v197, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  %v199 = call float @llvm.experimental.constrained.fmul.f32(float %v186, float %v198, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  %v200 = call float @llvm.experimental.constrained.fadd.f32(float %v193, float %v199, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  %v201 = call float @llvm.experimental.constrained.fmul.f32(float %v186, float %v200, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  %v202 = call float @llvm.experimental.constrained.fadd.f32(float %v192, float %v201, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  %v203 = call float @llvm.experimental.constrained.fmul.f32(float %v186, float %v202, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  %v204 = call float @llvm.experimental.constrained.fadd.f32(float %v190, float %v203, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  %v205 = call float @llvm.experimental.constrained.fmul.f32(float %v185, float %v204, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  %v206 = call float @llvm.experimental.constrained.fadd.f32(float %v188, float %v205, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  %bits207 = bitcast float %v206 to i32
  %neg207 = xor i32 %bits207, -2147483648
  %v207 = bitcast i32 %neg207 to float
  %v208 = call i1 @llvm.experimental.constrained.fcmp.f32(float %v206, float %v207, metadata !"oeq", metadata !"fpexcept.strict") strictfp
  %v210 = call float @llvm.experimental.constrained.fmul.f32(float %v162, float %v209, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  %v211 = select i1 %v208, float %v210, float %v206
  %v212 = call float @llvm.experimental.constrained.fmul.f32(float %v211, float %v160, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  %v213 = call float @llvm.experimental.constrained.fmul.f32(float %v212, float %v161, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  %v215 = call float @llvm.experimental.constrained.fdiv.f32(float %v159, float %rate, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  %v216 = call float @llvm.experimental.constrained.fadd.f32(float %v162, float %v215, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  %v218 = call i1 @llvm.experimental.constrained.fcmp.f32(float %v216, float %v217, metadata !"oge", metadata !"fpexcept.strict") strictfp
  %v220 = call float @llvm.experimental.constrained.fsub.f32(float %v216, float %v219, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  %v221 = select i1 %v218, float %v220, float %v216
  %v223 = add i32 %v163, 1
  %v224 = call i1 @llvm.experimental.constrained.fcmp.f32(float %v157, float %v158, metadata !"une", metadata !"fpexcept.strict") strictfp
  %ptr225 = getelementptr i8, ptr %context, i64 32
  %v225 = load volatile float, ptr %ptr225, align 4
  %v226 = select i1 %v166, float %v225, float %v221
  %ptr227 = getelementptr i8, ptr %context, i64 36
  %v227 = load volatile i32, ptr %ptr227, align 4
  %v228 = select i1 %v166, i32 %v227, i32 %v223
  %ptr229 = getelementptr i8, ptr %context, i64 40
  %v229 = load volatile float, ptr %ptr229, align 4
  %v230 = select i1 %v166, float %v229, float %v157
  %ptr231 = getelementptr i8, ptr %context, i64 44
  %state_word231 = load volatile i32, ptr %ptr231, align 4
  %v231 = icmp ne i32 %state_word231, 0
  %v232 = select i1 %v166, i1 %v231, i1 %v224
  %v233 = call float @llvm.experimental.constrained.fadd.f32(float %v156, float %v213, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  %v234 = select i1 %v166, float %v156, float %v233
  %ptr235 = getelementptr i8, ptr %parameters, i64 48
  %v235 = load volatile float, ptr %ptr235, align 4
  %ptr236 = getelementptr i8, ptr %parameters, i64 52
  %v236 = load volatile float, ptr %ptr236, align 4
  %ptr237 = getelementptr i8, ptr %parameters, i64 56
  %v237 = load volatile float, ptr %ptr237, align 4
  %ptr238 = getelementptr i8, ptr %parameters, i64 60
  %v238 = load volatile float, ptr %ptr238, align 4
  %ptr239 = getelementptr i8, ptr %parameters, i64 64
  %v239 = load volatile float, ptr %ptr239, align 4
  %ptr240 = getelementptr i8, ptr %context, i64 48
  %v240 = load volatile float, ptr %ptr240, align 4
  %ptr241 = getelementptr i8, ptr %context, i64 52
  %v241 = load volatile i32, ptr %ptr241, align 4
  %ptr242 = getelementptr i8, ptr %context, i64 56
  %v242 = load volatile float, ptr %ptr242, align 4
  %ptr243 = getelementptr i8, ptr %context, i64 60
  %state_word243 = load volatile i32, ptr %ptr243, align 4
  %v243 = icmp ne i32 %state_word243, 0
  %v244 = call i1 @llvm.experimental.constrained.fcmp.f32(float %v235, float %v236, metadata !"oeq", metadata !"fpexcept.strict") strictfp
  %v246 = call float @llvm.experimental.constrained.fadd.f32(float %v240, float %v245, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  %v248 = call float @llvm.experimental.constrained.fsub.f32(float %v246, float %v247, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  %v249 = call float @llvm.experimental.constrained.fsub.f32(float %v240, float %v248, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  %v251 = call float @llvm.experimental.constrained.fadd.f32(float %v249, float %v250, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  %v253 = call float @llvm.experimental.constrained.fsub.f32(float %v251, float %v252, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  %v254 = call float @llvm.experimental.constrained.fsub.f32(float %v249, float %v253, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  %v256 = call float @llvm.experimental.constrained.fsub.f32(float %v255, float %v254, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  %bits258 = bitcast float %v257 to i32
  %neg258 = xor i32 %bits258, -2147483648
  %v258 = bitcast i32 %neg258 to float
  %v259 = call float @llvm.experimental.constrained.fsub.f32(float %v258, float %v254, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  %v260 = call i1 @llvm.experimental.constrained.fcmp.f32(float %v256, float %v254, metadata !"olt", metadata !"fpexcept.strict") strictfp
  %v261 = call i1 @llvm.experimental.constrained.fcmp.f32(float %v259, float %v254, metadata !"ogt", metadata !"fpexcept.strict") strictfp
  %v262 = select i1 %v261, float %v259, float %v254
  %v263 = select i1 %v260, float %v256, float %v262
  %v264 = call float @llvm.experimental.constrained.fmul.f32(float %v263, float %v263, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  %v266 = call float @llvm.experimental.constrained.fmul.f32(float %v263, float %v265, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  %bits268 = bitcast float %v267 to i32
  %neg268 = xor i32 %bits268, -2147483648
  %v268 = bitcast i32 %neg268 to float
  %bits270 = bitcast float %v269 to i32
  %neg270 = xor i32 %bits270, -2147483648
  %v270 = bitcast i32 %neg270 to float
  %bits273 = bitcast float %v272 to i32
  %neg273 = xor i32 %bits273, -2147483648
  %v273 = bitcast i32 %neg273 to float
  %v275 = call float @llvm.experimental.constrained.fmul.f32(float %v264, float %v274, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  %v276 = call float @llvm.experimental.constrained.fadd.f32(float %v273, float %v275, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  %v277 = call float @llvm.experimental.constrained.fmul.f32(float %v264, float %v276, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  %v278 = call float @llvm.experimental.constrained.fadd.f32(float %v271, float %v277, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  %v279 = call float @llvm.experimental.constrained.fmul.f32(float %v264, float %v278, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  %v280 = call float @llvm.experimental.constrained.fadd.f32(float %v270, float %v279, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  %v281 = call float @llvm.experimental.constrained.fmul.f32(float %v264, float %v280, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  %v282 = call float @llvm.experimental.constrained.fadd.f32(float %v268, float %v281, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  %v283 = call float @llvm.experimental.constrained.fmul.f32(float %v263, float %v282, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  %v284 = call float @llvm.experimental.constrained.fadd.f32(float %v266, float %v283, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  %bits285 = bitcast float %v284 to i32
  %neg285 = xor i32 %bits285, -2147483648
  %v285 = bitcast i32 %neg285 to float
  %v286 = call i1 @llvm.experimental.constrained.fcmp.f32(float %v284, float %v285, metadata !"oeq", metadata !"fpexcept.strict") strictfp
  %v288 = call float @llvm.experimental.constrained.fmul.f32(float %v240, float %v287, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  %v289 = select i1 %v286, float %v288, float %v284
  %v290 = call float @llvm.experimental.constrained.fmul.f32(float %v289, float %v238, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  %v291 = call float @llvm.experimental.constrained.fmul.f32(float %v290, float %v239, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  %v293 = call float @llvm.experimental.constrained.fdiv.f32(float %v237, float %rate, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  %v294 = call float @llvm.experimental.constrained.fadd.f32(float %v240, float %v293, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  %v296 = call i1 @llvm.experimental.constrained.fcmp.f32(float %v294, float %v295, metadata !"oge", metadata !"fpexcept.strict") strictfp
  %v298 = call float @llvm.experimental.constrained.fsub.f32(float %v294, float %v297, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  %v299 = select i1 %v296, float %v298, float %v294
  %v301 = add i32 %v241, 1
  %v302 = call i1 @llvm.experimental.constrained.fcmp.f32(float %v235, float %v236, metadata !"une", metadata !"fpexcept.strict") strictfp
  %ptr303 = getelementptr i8, ptr %context, i64 48
  %v303 = load volatile float, ptr %ptr303, align 4
  %v304 = select i1 %v244, float %v303, float %v299
  %ptr305 = getelementptr i8, ptr %context, i64 52
  %v305 = load volatile i32, ptr %ptr305, align 4
  %v306 = select i1 %v244, i32 %v305, i32 %v301
  %ptr307 = getelementptr i8, ptr %context, i64 56
  %v307 = load volatile float, ptr %ptr307, align 4
  %v308 = select i1 %v244, float %v307, float %v235
  %ptr309 = getelementptr i8, ptr %context, i64 60
  %state_word309 = load volatile i32, ptr %ptr309, align 4
  %v309 = icmp ne i32 %state_word309, 0
  %v310 = select i1 %v244, i1 %v309, i1 %v302
  %v311 = call float @llvm.experimental.constrained.fadd.f32(float %v234, float %v291, metadata !"round.dynamic", metadata !"fpexcept.strict") strictfp
  %v312 = select i1 %v244, float %v234, float %v311
  %commit_dst0 = getelementptr i8, ptr %context, i64 0
  store volatile float %v70, ptr %commit_dst0, align 4
  %commit_dst1 = getelementptr i8, ptr %context, i64 4
  store volatile i32 %v72, ptr %commit_dst1, align 4
  %commit_dst2 = getelementptr i8, ptr %context, i64 8
  store volatile float %v74, ptr %commit_dst2, align 4
  %commit_word3 = zext i1 %v76 to i32
  %commit_dst3 = getelementptr i8, ptr %context, i64 12
  store volatile i32 %commit_word3, ptr %commit_dst3, align 4
  %commit_dst4 = getelementptr i8, ptr %context, i64 16
  store volatile float %v148, ptr %commit_dst4, align 4
  %commit_dst5 = getelementptr i8, ptr %context, i64 20
  store volatile i32 %v150, ptr %commit_dst5, align 4
  %commit_dst6 = getelementptr i8, ptr %context, i64 24
  store volatile float %v152, ptr %commit_dst6, align 4
  %commit_word7 = zext i1 %v154 to i32
  %commit_dst7 = getelementptr i8, ptr %context, i64 28
  store volatile i32 %commit_word7, ptr %commit_dst7, align 4
  %commit_dst8 = getelementptr i8, ptr %context, i64 32
  store volatile float %v226, ptr %commit_dst8, align 4
  %commit_dst9 = getelementptr i8, ptr %context, i64 36
  store volatile i32 %v228, ptr %commit_dst9, align 4
  %commit_dst10 = getelementptr i8, ptr %context, i64 40
  store volatile float %v230, ptr %commit_dst10, align 4
  %commit_word11 = zext i1 %v232 to i32
  %commit_dst11 = getelementptr i8, ptr %context, i64 44
  store volatile i32 %commit_word11, ptr %commit_dst11, align 4
  %commit_dst12 = getelementptr i8, ptr %context, i64 48
  store volatile float %v304, ptr %commit_dst12, align 4
  %commit_dst13 = getelementptr i8, ptr %context, i64 52
  store volatile i32 %v306, ptr %commit_dst13, align 4
  %commit_dst14 = getelementptr i8, ptr %context, i64 56
  store volatile float %v308, ptr %commit_dst14, align 4
  %commit_word15 = zext i1 %v310 to i32
  %commit_dst15 = getelementptr i8, ptr %context, i64 60
  store volatile i32 %commit_word15, ptr %commit_dst15, align 4
  %destination = getelementptr float, ptr %output_ptr, i64 %frame
  store volatile float %v312, ptr %destination, align 4
  %next = add nuw i64 %frame, 1
  %more = icmp ult i64 %next, %frames
  br i1 %more, label %loop, label %restore
restore:
  call void asm sideeffect "ldmxcsr $0", "*m,~{memory}"(ptr elementtype(i32) %fpsaved) strictfp
  br label %done
done:
  ret void
}

@mq_descriptor_v1 = private constant [5424 x i8] c"\4D\51\43\31\30\15\00\00\01\00\00\00\00\00\00\00\4B\01\00\00\10\00\00\00\11\00\00\00\00\10\00\00\00\04\00\00\C0\9F\00\00\00\00\00\00\01\00\00\00\01\00\00\00\F0\14\00\00\00\00\00\00\00\00\00\00\03\00\00\00\00\00\00\00\39\01\00\00\10\00\00\00\11\00\00\00\10\00\00\00\38\01\00\00\00\00\00\00\00\00\00\00\00\00\00\00\00\00\00\00\03\00\00\00\00\00\00\00\00\00\00\00\00\00\00\00\03\00\00\00\01\00\00\00\00\00\00\00\00\00\00\00\03\00\00\00\02\00\00\00\00\00\00\00\00\00\00\00\03\00\00\00\03\00\00\00\00\00\00\00\00\00\00\00\03\00\00\00\10\00\00\00\00\00\00\00\00\00\00\00\04\00\00\00\00\00\00\00\00\00\00\00\00\00\00\00\04\00\00\00\01\00\00\00\00\00\00\00\00\00\00\00\04\00\00\00\02\00\00\00\00\00\00\00\00\00\00\00\04\00\00\00\03\00\00\00\00\00\00\00\00\00\00\00\0B\00\00\00\01\00\00\00\02\00\00\00\00\00\00\00\00\00\00\00\00\00\40\4B\00\00\00\00\00\00\00\00\06\00\00\00\06\00\00\00\0B\00\00\00\00\00\00\00\00\00\00\00\00\00\40\4B\00\00\00\00\00\00\00\00\07\00\00\00\0C\00\00\00\0D\00\00\00\00\00\00\00\07\00\00\00\06\00\00\00\0E\00\00\00\00\00\00\00\00\00\00\00\00\00\40\4B\00\00\00\00\00\00\00\00\06\00\00\00\0F\00\00\00\10\00\00\00\00\00\00\00\00\00\00\00\00\00\40\4B\00\00\00\00\00\00\00\00\07\00\00\00\11\00\00\00\12\00\00\00\00\00\00\00\07\00\00\00\0F\00\00\00\13\00\00\00\00\00\00\00\00\00\00\00\00\00\00\3F\00\00\00\00\00\00\00\00\07\00\00\00\15\00\00\00\14\00\00\00\00\00\00\00\00\00\00\00\00\00\00\3F\00\00\00\00\00\00\00\00\05\00\00\00\17\00\00\00\00\00\00\00\00\00\00\00\07\00\00\00\18\00\00\00\14\00\00\00\00\00\00\00\0D\00\00\00\16\00\00\00\14\00\00\00\00\00\00\00\0F\00\00\00\19\00\00\00\14\00\00\00\00\00\00\00\16\00\00\00\1B\00\00\00\19\00\00\00\14\00\00\00\16\00\00\00\1A\00\00\00\16\00\00\00\1C\00\00\00\08\00\00\00\1D\00\00\00\1D\00\00\00\00\00\00\00\00\00\00\00\DB\0F\C9\40\00\00\00\00\00\00\00\00\08\00\00\00\1D\00\00\00\1F\00\00\00\00\00\00\00\00\00\00\00\2F\96\5F\34\00\00\00\00\00\00\00\00\05\00\00\00\21\00\00\00\00\00\00\00\00\00\00\00\00\00\00\00\E1\5D\25\42\00\00\00\00\00\00\00\00\05\00\00\00\23\00\00\00\00\00\00\00\00\00\00\00\00\00\00\00\58\34\A3\42\00\00\00\00\00\00\00\00\00\00\00\00\65\26\99\42\00\00\00\00\00\00\00\00\05\00\00\00\26\00\00\00\00\00\00\00\00\00\00\00\00\00\00\00\F8\D7\1E\42\00\00\00\00\00\00\00\00\08\00\00\00\1E\00\00\00\28\00\00\00\00\00\00\00\06\00\00\00\27\00\00\00\29\00\00\00\00\00\00\00\08\00\00\00\1E\00\00\00\2A\00\00\00\00\00\00\00\06\00\00\00\25\00\00\00\2B\00\00\00\00\00\00\00\08\00\00\00\1E\00\00\00\2C\00\00\00\00\00\00\00\06\00\00\00\24\00\00\00\2D\00\00\00\00\00\00\00\08\00\00\00\1E\00\00\00\2E\00\00\00\00\00\00\00\06\00\00\00\22\00\00\00\2F\00\00\00\00\00\00\00\08\00\00\00\1D\00\00\00\30\00\00\00\00\00\00\00\06\00\00\00\20\00\00\00\31\00\00\00\00\00\00\00\05\00\00\00\32\00\00\00\00\00\00\00\00\00\00\00\0B\00\00\00\32\00\00\00\33\00\00\00\00\00\00\00\00\00\00\00\00\00\00\00\00\00\00\00\00\00\00\00\08\00\00\00\06\00\00\00\35\00\00\00\00\00\00\00\16\00\00\00\34\00\00\00\36\00\00\00\32\00\00\00\08\00\00\00\37\00\00\00\04\00\00\00\00\00\00\00\08\00\00\00\38\00\00\00\05\00\00\00\00\00\00\00\02\00\00\00\00\00\00\00\00\00\00\00\00\00\00\00\09\00\00\00\03\00\00\00\3A\00\00\00\00\00\00\00\06\00\00\00\06\00\00\00\3B\00\00\00\00\00\00\00\00\00\00\00\00\00\80\3F\00\00\00\00\00\00\00\00\10\00\00\00\3C\00\00\00\3D\00\00\00\00\00\00\00\00\00\00\00\00\00\80\3F\00\00\00\00\00\00\00\00\07\00\00\00\3C\00\00\00\3F\00\00\00\00\00\00\00\16\00\00\00\3E\00\00\00\40\00\00\00\3C\00\00\00\17\00\00\00\01\00\00\00\00\00\00\00\00\00\00\00\19\00\00\00\07\00\00\00\42\00\00\00\00\00\00\00\0C\00\00\00\01\00\00\00\02\00\00\00\00\00\00\00\04\00\00\00\00\00\00\00\00\00\00\00\00\00\00\00\16\00\00\00\0A\00\00\00\45\00\00\00\41\00\00\00\04\00\00\00\01\00\00\00\00\00\00\00\00\00\00\00\16\00\00\00\0A\00\00\00\47\00\00\00\43\00\00\00\04\00\00\00\02\00\00\00\00\00\00\00\00\00\00\00\16\00\00\00\0A\00\00\00\49\00\00\00\01\00\00\00\04\00\00\00\03\00\00\00\00\00\00\00\00\00\00\00\16\00\00\00\0A\00\00\00\4B\00\00\00\44\00\00\00\06\00\00\00\00\00\00\00\39\00\00\00\00\00\00\00\16\00\00\00\0A\00\00\00\00\00\00\00\4D\00\00\00\03\00\00\00\04\00\00\00\00\00\00\00\00\00\00\00\03\00\00\00\05\00\00\00\00\00\00\00\00\00\00\00\03\00\00\00\06\00\00\00\00\00\00\00\00\00\00\00\03\00\00\00\07\00\00\00\00\00\00\00\00\00\00\00\03\00\00\00\10\00\00\00\00\00\00\00\00\00\00\00\04\00\00\00\04\00\00\00\00\00\00\00\00\00\00\00\04\00\00\00\05\00\00\00\00\00\00\00\00\00\00\00\04\00\00\00\06\00\00\00\00\00\00\00\00\00\00\00\04\00\00\00\07\00\00\00\00\00\00\00\00\00\00\00\0B\00\00\00\4F\00\00\00\50\00\00\00\00\00\00\00\00\00\00\00\00\00\40\4B\00\00\00\00\00\00\00\00\06\00\00\00\54\00\00\00\59\00\00\00\00\00\00\00\00\00\00\00\00\00\40\4B\00\00\00\00\00\00\00\00\07\00\00\00\5A\00\00\00\5B\00\00\00\00\00\00\00\07\00\00\00\54\00\00\00\5C\00\00\00\00\00\00\00\00\00\00\00\00\00\40\4B\00\00\00\00\00\00\00\00\06\00\00\00\5D\00\00\00\5E\00\00\00\00\00\00\00\00\00\00\00\00\00\40\4B\00\00\00\00\00\00\00\00\07\00\00\00\5F\00\00\00\60\00\00\00\00\00\00\00\07\00\00\00\5D\00\00\00\61\00\00\00\00\00\00\00\00\00\00\00\00\00\00\3F\00\00\00\00\00\00\00\00\07\00\00\00\63\00\00\00\62\00\00\00\00\00\00\00\00\00\00\00\00\00\00\3F\00\00\00\00\00\00\00\00\05\00\00\00\65\00\00\00\00\00\00\00\00\00\00\00\07\00\00\00\66\00\00\00\62\00\00\00\00\00\00\00\0D\00\00\00\64\00\00\00\62\00\00\00\00\00\00\00\0F\00\00\00\67\00\00\00\62\00\00\00\00\00\00\00\16\00\00\00\69\00\00\00\67\00\00\00\62\00\00\00\16\00\00\00\68\00\00\00\64\00\00\00\6A\00\00\00\08\00\00\00\6B\00\00\00\6B\00\00\00\00\00\00\00\00\00\00\00\DB\0F\C9\40\00\00\00\00\00\00\00\00\08\00\00\00\6B\00\00\00\6D\00\00\00\00\00\00\00\00\00\00\00\2F\96\5F\34\00\00\00\00\00\00\00\00\05\00\00\00\6F\00\00\00\00\00\00\00\00\00\00\00\00\00\00\00\E1\5D\25\42\00\00\00\00\00\00\00\00\05\00\00\00\71\00\00\00\00\00\00\00\00\00\00\00\00\00\00\00\58\34\A3\42\00\00\00\00\00\00\00\00\00\00\00\00\65\26\99\42\00\00\00\00\00\00\00\00\05\00\00\00\74\00\00\00\00\00\00\00\00\00\00\00\00\00\00\00\F8\D7\1E\42\00\00\00\00\00\00\00\00\08\00\00\00\6C\00\00\00\76\00\00\00\00\00\00\00\06\00\00\00\75\00\00\00\77\00\00\00\00\00\00\00\08\00\00\00\6C\00\00\00\78\00\00\00\00\00\00\00\06\00\00\00\73\00\00\00\79\00\00\00\00\00\00\00\08\00\00\00\6C\00\00\00\7A\00\00\00\00\00\00\00\06\00\00\00\72\00\00\00\7B\00\00\00\00\00\00\00\08\00\00\00\6C\00\00\00\7C\00\00\00\00\00\00\00\06\00\00\00\70\00\00\00\7D\00\00\00\00\00\00\00\08\00\00\00\6B\00\00\00\7E\00\00\00\00\00\00\00\06\00\00\00\6E\00\00\00\7F\00\00\00\00\00\00\00\05\00\00\00\80\00\00\00\00\00\00\00\00\00\00\00\0B\00\00\00\80\00\00\00\81\00\00\00\00\00\00\00\00\00\00\00\00\00\00\00\00\00\00\00\00\00\00\00\08\00\00\00\54\00\00\00\83\00\00\00\00\00\00\00\16\00\00\00\82\00\00\00\84\00\00\00\80\00\00\00\08\00\00\00\85\00\00\00\52\00\00\00\00\00\00\00\08\00\00\00\86\00\00\00\53\00\00\00\00\00\00\00\02\00\00\00\00\00\00\00\00\00\00\00\00\00\00\00\09\00\00\00\51\00\00\00\88\00\00\00\00\00\00\00\06\00\00\00\54\00\00\00\89\00\00\00\00\00\00\00\00\00\00\00\00\00\80\3F\00\00\00\00\00\00\00\00\10\00\00\00\8A\00\00\00\8B\00\00\00\00\00\00\00\00\00\00\00\00\00\80\3F\00\00\00\00\00\00\00\00\07\00\00\00\8A\00\00\00\8D\00\00\00\00\00\00\00\16\00\00\00\8C\00\00\00\8E\00\00\00\8A\00\00\00\17\00\00\00\01\00\00\00\00\00\00\00\00\00\00\00\19\00\00\00\55\00\00\00\90\00\00\00\00\00\00\00\0C\00\00\00\4F\00\00\00\50\00\00\00\00\00\00\00\04\00\00\00\04\00\00\00\00\00\00\00\00\00\00\00\16\00\00\00\58\00\00\00\93\00\00\00\8F\00\00\00\04\00\00\00\05\00\00\00\00\00\00\00\00\00\00\00\16\00\00\00\58\00\00\00\95\00\00\00\91\00\00\00\04\00\00\00\06\00\00\00\00\00\00\00\00\00\00\00\16\00\00\00\58\00\00\00\97\00\00\00\4F\00\00\00\04\00\00\00\07\00\00\00\00\00\00\00\00\00\00\00\16\00\00\00\58\00\00\00\99\00\00\00\92\00\00\00\06\00\00\00\4E\00\00\00\87\00\00\00\00\00\00\00\16\00\00\00\58\00\00\00\4E\00\00\00\9B\00\00\00\03\00\00\00\08\00\00\00\00\00\00\00\00\00\00\00\03\00\00\00\09\00\00\00\00\00\00\00\00\00\00\00\03\00\00\00\0A\00\00\00\00\00\00\00\00\00\00\00\03\00\00\00\0B\00\00\00\00\00\00\00\00\00\00\00\03\00\00\00\10\00\00\00\00\00\00\00\00\00\00\00\04\00\00\00\08\00\00\00\00\00\00\00\00\00\00\00\04\00\00\00\09\00\00\00\00\00\00\00\00\00\00\00\04\00\00\00\0A\00\00\00\00\00\00\00\00\00\00\00\04\00\00\00\0B\00\00\00\00\00\00\00\00\00\00\00\0B\00\00\00\9D\00\00\00\9E\00\00\00\00\00\00\00\00\00\00\00\00\00\40\4B\00\00\00\00\00\00\00\00\06\00\00\00\A2\00\00\00\A7\00\00\00\00\00\00\00\00\00\00\00\00\00\40\4B\00\00\00\00\00\00\00\00\07\00\00\00\A8\00\00\00\A9\00\00\00\00\00\00\00\07\00\00\00\A2\00\00\00\AA\00\00\00\00\00\00\00\00\00\00\00\00\00\40\4B\00\00\00\00\00\00\00\00\06\00\00\00\AB\00\00\00\AC\00\00\00\00\00\00\00\00\00\00\00\00\00\40\4B\00\00\00\00\00\00\00\00\07\00\00\00\AD\00\00\00\AE\00\00\00\00\00\00\00\07\00\00\00\AB\00\00\00\AF\00\00\00\00\00\00\00\00\00\00\00\00\00\00\3F\00\00\00\00\00\00\00\00\07\00\00\00\B1\00\00\00\B0\00\00\00\00\00\00\00\00\00\00\00\00\00\00\3F\00\00\00\00\00\00\00\00\05\00\00\00\B3\00\00\00\00\00\00\00\00\00\00\00\07\00\00\00\B4\00\00\00\B0\00\00\00\00\00\00\00\0D\00\00\00\B2\00\00\00\B0\00\00\00\00\00\00\00\0F\00\00\00\B5\00\00\00\B0\00\00\00\00\00\00\00\16\00\00\00\B7\00\00\00\B5\00\00\00\B0\00\00\00\16\00\00\00\B6\00\00\00\B2\00\00\00\B8\00\00\00\08\00\00\00\B9\00\00\00\B9\00\00\00\00\00\00\00\00\00\00\00\DB\0F\C9\40\00\00\00\00\00\00\00\00\08\00\00\00\B9\00\00\00\BB\00\00\00\00\00\00\00\00\00\00\00\2F\96\5F\34\00\00\00\00\00\00\00\00\05\00\00\00\BD\00\00\00\00\00\00\00\00\00\00\00\00\00\00\00\E1\5D\25\42\00\00\00\00\00\00\00\00\05\00\00\00\BF\00\00\00\00\00\00\00\00\00\00\00\00\00\00\00\58\34\A3\42\00\00\00\00\00\00\00\00\00\00\00\00\65\26\99\42\00\00\00\00\00\00\00\00\05\00\00\00\C2\00\00\00\00\00\00\00\00\00\00\00\00\00\00\00\F8\D7\1E\42\00\00\00\00\00\00\00\00\08\00\00\00\BA\00\00\00\C4\00\00\00\00\00\00\00\06\00\00\00\C3\00\00\00\C5\00\00\00\00\00\00\00\08\00\00\00\BA\00\00\00\C6\00\00\00\00\00\00\00\06\00\00\00\C1\00\00\00\C7\00\00\00\00\00\00\00\08\00\00\00\BA\00\00\00\C8\00\00\00\00\00\00\00\06\00\00\00\C0\00\00\00\C9\00\00\00\00\00\00\00\08\00\00\00\BA\00\00\00\CA\00\00\00\00\00\00\00\06\00\00\00\BE\00\00\00\CB\00\00\00\00\00\00\00\08\00\00\00\B9\00\00\00\CC\00\00\00\00\00\00\00\06\00\00\00\BC\00\00\00\CD\00\00\00\00\00\00\00\05\00\00\00\CE\00\00\00\00\00\00\00\00\00\00\00\0B\00\00\00\CE\00\00\00\CF\00\00\00\00\00\00\00\00\00\00\00\00\00\00\00\00\00\00\00\00\00\00\00\08\00\00\00\A2\00\00\00\D1\00\00\00\00\00\00\00\16\00\00\00\D0\00\00\00\D2\00\00\00\CE\00\00\00\08\00\00\00\D3\00\00\00\A0\00\00\00\00\00\00\00\08\00\00\00\D4\00\00\00\A1\00\00\00\00\00\00\00\02\00\00\00\00\00\00\00\00\00\00\00\00\00\00\00\09\00\00\00\9F\00\00\00\D6\00\00\00\00\00\00\00\06\00\00\00\A2\00\00\00\D7\00\00\00\00\00\00\00\00\00\00\00\00\00\80\3F\00\00\00\00\00\00\00\00\10\00\00\00\D8\00\00\00\D9\00\00\00\00\00\00\00\00\00\00\00\00\00\80\3F\00\00\00\00\00\00\00\00\07\00\00\00\D8\00\00\00\DB\00\00\00\00\00\00\00\16\00\00\00\DA\00\00\00\DC\00\00\00\D8\00\00\00\17\00\00\00\01\00\00\00\00\00\00\00\00\00\00\00\19\00\00\00\A3\00\00\00\DE\00\00\00\00\00\00\00\0C\00\00\00\9D\00\00\00\9E\00\00\00\00\00\00\00\04\00\00\00\08\00\00\00\00\00\00\00\00\00\00\00\16\00\00\00\A6\00\00\00\E1\00\00\00\DD\00\00\00\04\00\00\00\09\00\00\00\00\00\00\00\00\00\00\00\16\00\00\00\A6\00\00\00\E3\00\00\00\DF\00\00\00\04\00\00\00\0A\00\00\00\00\00\00\00\00\00\00\00\16\00\00\00\A6\00\00\00\E5\00\00\00\9D\00\00\00\04\00\00\00\0B\00\00\00\00\00\00\00\00\00\00\00\16\00\00\00\A6\00\00\00\E7\00\00\00\E0\00\00\00\06\00\00\00\9C\00\00\00\D5\00\00\00\00\00\00\00\16\00\00\00\A6\00\00\00\9C\00\00\00\E9\00\00\00\03\00\00\00\0C\00\00\00\00\00\00\00\00\00\00\00\03\00\00\00\0D\00\00\00\00\00\00\00\00\00\00\00\03\00\00\00\0E\00\00\00\00\00\00\00\00\00\00\00\03\00\00\00\0F\00\00\00\00\00\00\00\00\00\00\00\03\00\00\00\10\00\00\00\00\00\00\00\00\00\00\00\04\00\00\00\0C\00\00\00\00\00\00\00\00\00\00\00\04\00\00\00\0D\00\00\00\00\00\00\00\00\00\00\00\04\00\00\00\0E\00\00\00\00\00\00\00\00\00\00\00\04\00\00\00\0F\00\00\00\00\00\00\00\00\00\00\00\0B\00\00\00\EB\00\00\00\EC\00\00\00\00\00\00\00\00\00\00\00\00\00\40\4B\00\00\00\00\00\00\00\00\06\00\00\00\F0\00\00\00\F5\00\00\00\00\00\00\00\00\00\00\00\00\00\40\4B\00\00\00\00\00\00\00\00\07\00\00\00\F6\00\00\00\F7\00\00\00\00\00\00\00\07\00\00\00\F0\00\00\00\F8\00\00\00\00\00\00\00\00\00\00\00\00\00\40\4B\00\00\00\00\00\00\00\00\06\00\00\00\F9\00\00\00\FA\00\00\00\00\00\00\00\00\00\00\00\00\00\40\4B\00\00\00\00\00\00\00\00\07\00\00\00\FB\00\00\00\FC\00\00\00\00\00\00\00\07\00\00\00\F9\00\00\00\FD\00\00\00\00\00\00\00\00\00\00\00\00\00\00\3F\00\00\00\00\00\00\00\00\07\00\00\00\FF\00\00\00\FE\00\00\00\00\00\00\00\00\00\00\00\00\00\00\3F\00\00\00\00\00\00\00\00\05\00\00\00\01\01\00\00\00\00\00\00\00\00\00\00\07\00\00\00\02\01\00\00\FE\00\00\00\00\00\00\00\0D\00\00\00\00\01\00\00\FE\00\00\00\00\00\00\00\0F\00\00\00\03\01\00\00\FE\00\00\00\00\00\00\00\16\00\00\00\05\01\00\00\03\01\00\00\FE\00\00\00\16\00\00\00\04\01\00\00\00\01\00\00\06\01\00\00\08\00\00\00\07\01\00\00\07\01\00\00\00\00\00\00\00\00\00\00\DB\0F\C9\40\00\00\00\00\00\00\00\00\08\00\00\00\07\01\00\00\09\01\00\00\00\00\00\00\00\00\00\00\2F\96\5F\34\00\00\00\00\00\00\00\00\05\00\00\00\0B\01\00\00\00\00\00\00\00\00\00\00\00\00\00\00\E1\5D\25\42\00\00\00\00\00\00\00\00\05\00\00\00\0D\01\00\00\00\00\00\00\00\00\00\00\00\00\00\00\58\34\A3\42\00\00\00\00\00\00\00\00\00\00\00\00\65\26\99\42\00\00\00\00\00\00\00\00\05\00\00\00\10\01\00\00\00\00\00\00\00\00\00\00\00\00\00\00\F8\D7\1E\42\00\00\00\00\00\00\00\00\08\00\00\00\08\01\00\00\12\01\00\00\00\00\00\00\06\00\00\00\11\01\00\00\13\01\00\00\00\00\00\00\08\00\00\00\08\01\00\00\14\01\00\00\00\00\00\00\06\00\00\00\0F\01\00\00\15\01\00\00\00\00\00\00\08\00\00\00\08\01\00\00\16\01\00\00\00\00\00\00\06\00\00\00\0E\01\00\00\17\01\00\00\00\00\00\00\08\00\00\00\08\01\00\00\18\01\00\00\00\00\00\00\06\00\00\00\0C\01\00\00\19\01\00\00\00\00\00\00\08\00\00\00\07\01\00\00\1A\01\00\00\00\00\00\00\06\00\00\00\0A\01\00\00\1B\01\00\00\00\00\00\00\05\00\00\00\1C\01\00\00\00\00\00\00\00\00\00\00\0B\00\00\00\1C\01\00\00\1D\01\00\00\00\00\00\00\00\00\00\00\00\00\00\00\00\00\00\00\00\00\00\00\08\00\00\00\F0\00\00\00\1F\01\00\00\00\00\00\00\16\00\00\00\1E\01\00\00\20\01\00\00\1C\01\00\00\08\00\00\00\21\01\00\00\EE\00\00\00\00\00\00\00\08\00\00\00\22\01\00\00\EF\00\00\00\00\00\00\00\02\00\00\00\00\00\00\00\00\00\00\00\00\00\00\00\09\00\00\00\ED\00\00\00\24\01\00\00\00\00\00\00\06\00\00\00\F0\00\00\00\25\01\00\00\00\00\00\00\00\00\00\00\00\00\80\3F\00\00\00\00\00\00\00\00\10\00\00\00\26\01\00\00\27\01\00\00\00\00\00\00\00\00\00\00\00\00\80\3F\00\00\00\00\00\00\00\00\07\00\00\00\26\01\00\00\29\01\00\00\00\00\00\00\16\00\00\00\28\01\00\00\2A\01\00\00\26\01\00\00\17\00\00\00\01\00\00\00\00\00\00\00\00\00\00\00\19\00\00\00\F1\00\00\00\2C\01\00\00\00\00\00\00\0C\00\00\00\EB\00\00\00\EC\00\00\00\00\00\00\00\04\00\00\00\0C\00\00\00\00\00\00\00\00\00\00\00\16\00\00\00\F4\00\00\00\2F\01\00\00\2B\01\00\00\04\00\00\00\0D\00\00\00\00\00\00\00\00\00\00\00\16\00\00\00\F4\00\00\00\31\01\00\00\2D\01\00\00\04\00\00\00\0E\00\00\00\00\00\00\00\00\00\00\00\16\00\00\00\F4\00\00\00\33\01\00\00\EB\00\00\00\04\00\00\00\0F\00\00\00\00\00\00\00\00\00\00\00\16\00\00\00\F4\00\00\00\35\01\00\00\2E\01\00\00\06\00\00\00\EA\00\00\00\23\01\00\00\00\00\00\00\16\00\00\00\F4\00\00\00\EA\00\00\00\37\01\00\00\00\00\00\00\01\00\00\00\00\00\00\00\02\00\00\00\00\00\00\00\01\00\00\00\00\00\00\00\02\00\00\00\00\00\00\00\01\00\00\00\00\00\00\00\02\00\00\00\00\00\00\00\01\00\00\00\00\00\00\00\02\00\00\00\00\00\00\00\00\00\00\00\00\00\00\00\01\00\00\00\00\00\00\00\00\00\00\00\00\00\00\00\01\00\00\00\00\00\00\00\00\00\00\00\00\00\00\00\01\00\00\00\00\00\00\00\00\00\00\00\00\00\00\00\01\00\00\00\00\00\80\3F\00\00\00\00\00\80\3B\46\00\00\00\3E\00\00\80\3F\00\00\00\00\00\80\3B\46\00\00\00\3E\00\00\80\3F\00\00\00\00\00\80\3B\46\00\00\00\3E\00\00\80\3F\00\00\00\00\00\80\3B\46\00\00\00\3E\00\00\80\3F\00\00\00\00\46\00\00\00\01\00\00\00\48\00\00\00\02\00\00\00\4A\00\00\00\03\00\00\00\4C\00\00\00\04\00\00\00\94\00\00\00\05\00\00\00\96\00\00\00\06\00\00\00\98\00\00\00\07\00\00\00\9A\00\00\00\08\00\00\00\E2\00\00\00\09\00\00\00\E4\00\00\00\0A\00\00\00\E6\00\00\00\0B\00\00\00\E8\00\00\00\0C\00\00\00\30\01\00\00\0D\00\00\00\32\01\00\00\0E\00\00\00\34\01\00\00\0F\00\00\00\36\01\00\00", align 8
define ptr @mq_query_v1() nounwind {
entry:
  ret ptr @mq_descriptor_v1
}
