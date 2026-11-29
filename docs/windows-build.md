# Windows build in CI

XJAUS builds an unsigned x64 Windows NSIS installer by cross-compiling the Rust sidecar from Linux, then packaging the Electron desktop app. The workflow installs MinGW, Wine's 32-bit and 64-bit runtime, and Xvfb; the MSI target is skipped because WiX's MSI toolchain does not run reliably in Wine on the hosted runner.

The workflow is [windows-build.yml](../.github/workflows/windows-build.yml). The installer is available as a GitHub Actions artifact for seven days. A successful cross-build confirms packaging only; it does not replace native Windows installation or streaming validation.
