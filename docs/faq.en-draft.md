# JangmunZip (장문집) v0.1.0 Frequently Asked Questions for First-Time Users

This FAQ has been prepared for first-time users of JangmunZip v0.1.0, a compression program for Windows.  
Each question is presented as a standalone item so that you can read it separately or view only the items you need.

## Quick Start Steps

- Download: Download it from GitHub Releases and check the SHA-256 value.
- Run: Run the EXE file directly without installation.
- Compress: Select Compress from the right-click menu. For 7Z, an AES-256 password can be set, and the split size can be set in 100MB or 1GB units.
- Extract: Use Extract smartly from the right-click menu, or preview the contents and then extract only the files you need.

## 1. Can I use it right away without installation?

**Answer.** Yes. JangmunZip v0.1.0 is a single EXE file for Windows, and its file size is 7.82MiB. It can be run immediately without any installation process.

- You can download it from GitHub Releases.
- You can verify the SHA-256 of the file you received.
- winget registration is in progress. Please check the installation command after registration is complete.
- Updating: JangmunZip itself has no network communication and no auto-update. Download new versions from GitHub Releases and replace the existing EXE. Once the winget registration PR is merged, you will be able to update with `winget upgrade --id Jangmunin.JangmunZip`, but it is not merged yet, so this does not work yet.

## 2. Why does a Windows SmartScreen warning appear when I run it?

**Answer.** This program is not code-signed, so a Windows SmartScreen warning may appear when you run it.

- The warning does not always appear; it may appear in some cases.
- The official distribution source is GitHub Releases, and you can check the SHA-256 of the file you received.

## 3. Is it free? Can companies and public institutions also use it?

**Answer.** Yes. It can be used free of charge in companies and public institutions.

- All source code is publicly available and is under the MIT license.

## 4. Are there any ads, accounts, or collection of usage records?

**Answer.** No. It has no ads, accounts, or usage tracking, and it does not communicate over the network.

- You do not need to create an account or log in.

## 5. What formats can it compress?

**Answer.** Compression is supported only for the ZIP and 7Z formats.

- The compression level can be chosen from Fast, Normal, and Maximum.
- There is no feature to create new archives in ALZ, EGG, or RAR formats, and none will be added in the future.

## 6. What formats can it extract?

**Answer.** It supports extraction of the following formats.

- ZIP, 7Z, ALZ, EGG, RAR, TAR, GZ, BZ2, XZ, ZST, ISO
- EGG supports the store, deflate, bzip2, LZMA, and AZO methods; it also supports split and solid archives, as well as ZipCrypto, AES, and LEA passwords.
- ISO is supported as read-only.

## 7. What should I do if Korean filenames are garbled?

**Answer.** A feature automatically restores garbled Korean filenames during extraction.

- The supported methods are CP949, UTF-8, and macOS NFD.
- If filenames appear garbled, the automatic recovery feature works.

## 8. Can I create or extract password-protected archive files?

**Answer.** The scope of support differs between creation and extraction. The confirmed details are as follows.

- Creation: When compressing to 7Z, an AES-256 password can be set.
- Creation: ZIP does not support compression with a password.
- Extraction: Password-protected EGG supports the ZipCrypto, AES, and LEA methods.
- Extraction: Password-protected ZIP files using AES-128/192/256 are supported.

## 9. How do I split archives?

**Answer.** When compressing, the split size can be selected in 100MB or 1GB units for both ZIP and 7Z.

- When extracting, volumes are automatically reassembled starting from the .001 file.
- Extraction is also supported for split EGG files.

## 10. Are the right-click menu, drag and drop, and screen themes supported?

**Answer.** Yes. The following convenience features are supported.

- You can use Compress and Extract smartly from the right-click menu.
- You can use drag and drop for files.
- Light and dark themes are available.

## 11. Can I preview the contents before extracting?

**Answer.** Yes. You can preview the contents of an archive and extract only the files you need.

- Preview and selective extraction are supported.

## 12. How do safety measures and overwrite confirmation work when extracting?

**Answer.** Overwrite confirmation and safety measures work as follows.

- Overwrite: A confirmation window appears before overwriting, and Cancel is selected by default.
- Path traversal and zip bombs are blocked.
- MoTW (Mark of the Web) propagation: The security mark (MoTW) attached to the archive is also passed on to the extracted files.

---

## Review record (not for publication)

- Drafting: DeepSeek free model (opencode/deepseek-v4.1-flash-free), two-step prompt, 2 sessions (step 1 draft translation, step 2 clean-up). Whether any usage was charged is unconfirmed (free model).
- Source: docs/faq-draft.md body only; its Korean review record was not translated.
- Checked against the source: all 12 numbered questions and every bullet preserved; negations and limits intact (ALZ/EGG/RAR creation not supported and will not be added, ISO read-only, encrypted ZIP AES-128/192/256 extraction supported, ZIP password creation not supported, winget registration in progress, no code signing / SmartScreen may appear, overwrite defaults to Cancel, 7.82MiB, split 100MB/1GB, .001 reassembly).
- Fixed during review: right-click label "Extract smart" -> "Extract smartly" to match README.en.md; technical terms kept exact (AES-256, ZipCrypto, LEA, AZO, CP949, UTF-8, macOS NFD, SHA-256, MoTW, SmartScreen, winget).
- Removed: nothing. No promises beyond the source (no macOS support, auto-update, or winget install command).
- Left unconfirmed (carried over from the Korean draft): real-file checks for encrypted RAR/7Z extraction, SmartScreen step-by-step guidance, winget install command after registration completes.
