# Third-party components — private preview

- llama.cpp / ggml authors: MIT, pinned b10897 CPU Windows x64 archive. Upstream license in licenses/llama.cpp-MIT.txt (copied into package root). Archive source: https://github.com/ggml-org/llama.cpp/releases/tag/b10897
- Archive SHA-256: 1755dc055007b691fb8ac2552e6908cb3bb8dedc75df2aa6bd4a44d6a68662b2
- Qwen3.5-4B, Q4_K_M GGUF conversion from ggml-org: Apache-2.0 per upstream model card. Not bundled; explicit separate download.
  - https://huggingface.co/ggml-org/Qwen3.5-4B-GGUF
  - https://huggingface.co/Qwen/Qwen3.5-4B
  - https://huggingface.co/ggml-org/Qwen3.5-4B-GGUF/blob/main/Qwen3.5-4B-Q4_K_M.gguf
  - Expected file SHA-256: 217002fa8008ef4fc6d548353a3aebef055a96e6ff8e0e2c0953ef8254a89c14

The download URL tracks main but the SHA-256 is fixed: changed upstream bytes are rejected. This is the original text-only catalog entry. Compatibility, runtime security, and redistribution obligations (including all transitive Rust and runtime components) require review before public beta. This is not a complete public-release license audit.

The preview does not add Microsoft Visual C++ Redistributable files. Individual DLL and installer redistribution is subject to the [Microsoft redistribution conditions](https://learn.microsoft.com/cpp/windows/redistributing-visual-cpp-files), including applicable licenses and redistributable-file lists. App-local deployment remains subject to those conditions and needs compatibility testing for the pinned build before packaging.

## Optional Windows Vulkan runtime

- Official llama.cpp **b10897** Windows x64 Vulkan ZIP, 31,661,404 bytes. [Upstream release and asset metadata](https://github.com/ggml-org/llama.cpp/releases/tag/b10897).
- SHA-256 `3d84ca2e70ec806ae028126ed8322f0fbfcc9538eeb09e927a0d83f3e685427d`. The launcher uses the same upstream version as CPU. The runtime is MIT with applicable bundled third-party notices. Extraction preserves upstream files; GPU drivers are installed separately by the owner.
- The same upstream release offers CUDA and ROCm variants. Their distributions are not added to the installer. CUDA dependencies and vendor terms, and ROCm driver/device support, need separate verification.

## Additional optional model downloads

- **Qwen3.5 2B Q4_K_M**, Qwen multilingual weights converted by Unsloth, Apache-2.0, 1,280,835,840 bytes. SHA-256 `aaf42c8b7c3cab2bf3d69c355048d4a0ee9973d48f16c731c0520ee914699223`. [Upstream weights](https://huggingface.co/Qwen/Qwen3.5-2B) · [Quantization and LFS metadata](https://huggingface.co/unsloth/Qwen3.5-2B-GGUF/blob/main/Qwen3.5-2B-Q4_K_M.gguf).
- **Qwen2.5 Coder 7B Instruct Q4_K_M**, official Qwen GGUF, Apache-2.0, 4,683,073,536 bytes. SHA-256 `509287f78cb4d4cf6b3843734733b914b2c158e43e22a7f4bf5e963800894d3c`. [Model and license](https://huggingface.co/Qwen/Qwen2.5-Coder-7B-Instruct-GGUF) · [LFS metadata](https://huggingface.co/Qwen/Qwen2.5-Coder-7B-Instruct-GGUF/raw/main/qwen2.5-coder-7b-instruct-q4_k_m.gguf).
- Qwen3.5 4B remains the legacy default and its LFS pointer reports exactly 3,032,091,584 bytes. Downloads are pinned by SHA-256; changed upstream bytes fail verification. Model suggestions reflect memory and intended use, with no comparative Czech or coding quality claim.
