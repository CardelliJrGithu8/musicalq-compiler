# C086 bounded instruction-reference check

Native independently checked the seven additional forms against Intel's official Software Developer's Manual, revision 093, September 2026. [Official manual index](https://www.intel.com/content/www/us/en/developer/articles/technical/intel-sdm.html). These references constrain decoder fields and operand access; they establish no executed semantics, timing or compiler equivalence.

| Form | Reference and relevant constraint |
|---|---|
| CMOVB `0F42` / CMOVAE `0F43` | [Volume 2A](https://cdrdv2.intel.com/v1/dl/getContent/671199), printed 3-157/3-159: conditions use CF set/clear; destination is a register, source is register/memory. Memory-source access is unconditional even when the move is not taken. |
| CMP `3B` | Volume 2A, 3-161: register then register/memory; both operands are read, and flags change. |
| REX.W IMUL `6B` | Volume 2A, 3-451/3-452: signed immediate byte is extended for the selected operand width; destination register is written. C086 admits the encountered immediate 12 only. Page 3-453 identifies undefined flags that a later interpreter must not treat as preserved facts. |
| JBE `76` | Volume 2A, 3-499: branch when CF or ZF is set; signed relative byte is based on the next instruction address. |
| SETB `0F92` | [Volume 2B](https://cdrdv2.intel.com/v1/dl/getContent/671241), 4-623/4-624: byte destination write based on CF; ModRM register-selector bits are ignored, and flags do not change. |
| SUB `29` | Volume 2B, 4-685: register/memory destination is read and written; register source is read. |

The original six object listings remain trusted-tool presentations that must match independently decoded raw bytes. Synthetic changed listings remain labeled controls. C087 must supply separate finite semantic evidence, including conditional accesses, flags and event-segment state; this reference check does not supply that evidence.
