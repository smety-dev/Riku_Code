# Third-party components — private preview

- llama.cpp / ggml authors: MIT, pinned b10897 CPU Windows x64 archive. Upstream license in licenses/llama.cpp-MIT.txt (copied into package root). Archive source: https://github.com/ggml-org/llama.cpp/releases/tag/b10897
- Archive SHA-256: 1755dc055007b691fb8ac2552e6908cb3bb8dedc75df2aa6bd4a44d6a68662b2
- Qwen3.5-4B, Q4_K_M GGUF conversion from ggml-org: Apache-2.0 per upstream model card. Not bundled; explicit separate download.
  - https://huggingface.co/ggml-org/Qwen3.5-4B-GGUF
  - https://huggingface.co/Qwen/Qwen3.5-4B
  - https://huggingface.co/ggml-org/Qwen3.5-4B-GGUF/blob/main/Qwen3.5-4B-Q4_K_M.gguf
  - Expected file SHA-256: 217002fa8008ef4fc6d548353a3aebef055a96e6ff8e0e2c0953ef8254a89c14

The download URL tracks main but the SHA-256 is fixed: changed upstream bytes are rejected. Only this one text-only model is in the initial catalog. Compatibility, runtime security, and redistribution obligations (including all transitive Rust and runtime components) require review before public beta. This is not a complete public-release license audit.

The preview does not add Microsoft Visual C++ Redistributable files. Individual DLL and installer redistribution is subject to the [Microsoft redistribution conditions](https://learn.microsoft.com/cpp/windows/redistributing-visual-cpp-files), including applicable licenses and redistributable-file lists. App-local deployment remains subject to those conditions and needs compatibility testing for the pinned build before packaging.
