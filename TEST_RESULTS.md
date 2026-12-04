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
- PR #7: https://github.com/smety-dev/Riku_Code/actions/runs/46004571532 — Windows CI successful; adaptive reasoning, completion and preflight changes. See the later owner validation below.
- PR #8: https://github.com/smety-dev/Riku_Code/actions/runs/46005317740 — Windows CI successful; backend metrics changes, PR merged at snapshot. See the later owner validation below.
- Do not report a precise new test count unless read from actual logs. Do not rerun old CI to rediscover these recorded results.

## Owner validation after SETTINGS-01

Windows 11, Ryzen 5 3500U, 8 GB DDR4, integrated Radeon Vega, CPU-only llama.cpp, Qwen3.5-4B Q4_K_M at context 1024. Source: owner screenshots and report.

| Request | Input tokens | Generated tokens | First output | Total | Generation rate |
|---|---:|---:|---:|---:|---:|
| Simple Python script, Auto | 130 | 154 | 8.2 s | 42.1 s | 4.51 tok/s |
| Czech slang "cus", Auto | 293 | 77 | 20.0 s | 37.5 s | 4.35 tok/s |
| Czech slang "ču", Auto | 380 | 70 | 11.8 s | 28.0 s | 4.23 tok/s |
| Short Czech greeting after /clear, Fast | 84 | 23 | 6.5 s | 12.0 s | 3.94 tok/s |

The earlier 117.4 s greeting and 178.9 s script ending without a final answer give context. These comparisons are indicative and were not controlled benchmarks. Screenshots confirm settings save/restore, saved-model selection, catalog SHA-256 verification on explicit startup, managed readiness in 9.4 s after verification, Deep streaming, Esc cancellation, missing metrics shown as unavailable and requests rejected before readiness. The owner reported successful normal engine shutdown. Forced termination and settings reset were acknowledged without detailed screenshots. Weak recognition of Czech slang, verbosity, slow first output, longer-context latency, raw Markdown and the restored engine status remained issues.

## HARDWARE-01 local checks

A native ABI smoke fixture from PowerShell on the Ryzen notebook returned 4 physical cores and 8 logical processors and enumerated Radeon Vega 8 via DXGI. It reported 1,058,631,680 bytes of dedicated video memory, 3,725,072,384 bytes of shared system memory limit, a working Direct3D 12 device and UMA. These are driver-reported fields, and UMA uses system memory. This fixture exercised the API calls, not the application, compilation or GPU inference. Cargo was unavailable.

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

## GPU-01 and MODEL-02 local validation

Windows PowerShell 5.1 exercised nine synthetic ZIP cases: normal and verbatim-path extraction, parent traversal, an absolute drive path, a reserved filename, an alternate stream path, a case-fold collision, a symlink entry and excessive entry count. All passed. Official Vulkan and model SHA-256 values were checked against release and LFS metadata. No runtime archive or GGUF weights were fetched during validation. Cargo was unavailable, so Rust integration tests and actual GPU inference remain unverified.
