# Test evidence and regression checklist

## Physical test — 2026-11-27, before PR #7

Owner tested the private portable Windows CPU preview after PR #6. Source: owner screenshots and observations during the development session. No raw full inference logs or measured token rates were captured. Do not treat these results as testing later changes.

Hardware: Windows 11 x64; Huawei HN-WX9X, Ryzen 5 3500U (4C/8T), integrated Radeon Vega, 8 GB DDR4-2400 dual-channel, approximately 6.9 GiB usable RAM, approximately 3.5 GB available after closing apps, NVMe SSD. Model Qwen3.5-4B Q4_K_M (~3.03 GB), llama.cpp b10897 CPU, context 1024, GPU layers 0.

| Test | Observed result |
| --- | --- |
| Portable launch, terminal/fox rendering | Passed |
| CPU/RAM detection | Passed |
| Model download | First attempt timeout, curl code 28; retry completed |
| GGUF SHA-256 | Passed |
| Engine before VC update | Crashed, 0xC0000005 |
| Standalone engine --version before VC update | Crashed, PowerShell exit -1073741819, without loading model |
| Windows Event Viewer | Faulting MSVCP140.dll version 14.28.29334.0 |
| After Microsoft VC++ x64 Redistributable update to 14.52.37029 | Standalone --version worked; model loading and authenticated managed inference worked |
| Greeting: ahoj riku jak se mas | Final response after 117.4 s; poor Czech, excessive reasoning |
| Offline: Napiš jednoduchý Python skript, který sečte dvě čísla. | Inference ran without internet; 178.9 s; no visible final answer, misleading Stream completed |
| Esc and engine stop | Owner reported completing tests; precise outcomes not documented |
| Forced termination / child process tree | Not physically verified |
| Ollama / external native / GPU | Not physically verified |

Interpretation: updating VC++ resolved the observed crash on that machine; access violations have other possible causes. Reasoning budget/context exhaustion was suspected in the missing-answer case, not proven by a captured finish_reason. Do not infer actual token/s from these response times.

## Automated evidence (snapshot 2026-11-27)

- PR #6: https://github.com/smety-dev/Riku_Code/actions/runs/45994990895 — Windows CI successful, 32 tests passed per PR; one child fixture ignored at top level.
- PR #7: https://github.com/smety-dev/Riku_Code/actions/runs/46004571532 — Windows CI successful; adaptive reasoning, completion and preflight changes. Physical regression pending.
- PR #8: https://github.com/smety-dev/Riku_Code/actions/runs/46005317740 — Windows CI successful; backend metrics changes, PR merged at snapshot. Physical regression pending.
- Do not report a precise new test count unless read from actual logs. Do not rerun old CI to rediscover these recorded results.

## Next owner test (after relevant PRs merge)

Use the portable artifact from the Windows Portable Preview workflow dispatched on the appropriate main revision. Preserve the already verified model; copy it to the new package models directory or explicitly select it, and do not redownload unnecessarily. Use authorized personal hardware.

1. Start Riku, select model, context 1024, GPU 0; start engine. Record startup time and error if any.
2. /clear, /think auto; send exactly the prior greeting. Record final answer, total time, first answer time, backend token metrics if available.
3. /clear, repeat the Python request. Check actual code, final-answer completion, and length/error status.
4. Compare Fast and Deep with the same short prompt using /clear between runs. Check /reasoning show/hide; hidden output alone does not prove less reasoning.
5. Disconnect internet; repeat one request. Cancel a longer generation using Esc and send a new prompt. Check partial output is not treated as a completed turn.
6. /engine stop and confirm owned llama-server exits; separately test closing Riku and forced termination on the personal PC. Do not terminate unrelated processes.
7. Send screenshots or exact output, artifact/commit identity, machine, context/mode and measured times. If failed, capture error text and stop rather than repeatedly downloading or reinstalling.

For settings work add the restart/corrupt-config/missing-model checks listed in NEXT_TASK.md. Record new results with date, commit/PR, hardware and outcome. Keep untested cases explicitly unverified.
