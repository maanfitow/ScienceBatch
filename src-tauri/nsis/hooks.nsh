!macro NSIS_HOOK_POSTINSTALL
  ; Keep silent/unattended installs completely offline and zero-bloat
  IfSilent pandoc_done

  ; Skip prompt if Pandoc is already installed in ScienceBatch's managed tools directory
  IfFileExists "$LOCALAPPDATA\com.sciencebatch.editor\tools\pandoc\pandoc.exe" pandoc_done

  MessageBox MB_YESNO|MB_ICONQUESTION \
    "Install optional Word (.docx) export support using Pandoc 3.14?$\r$\n$\r$\n\
This downloads ~42 MB (SHA-256 verified, GPL-2.0-or-later) into your user profile.$\r$\n\
Choose No to keep the install offline; you can enable it later in Settings -> Project Resources." \
    IDNO pandoc_done

  nsExec::ExecToLog `powershell.exe -NoProfile -NonInteractive -ExecutionPolicy Bypass -Command "$$ErrorActionPreference = 'Stop'; $$url = 'https://github.com/jgm/pandoc/releases/download/3.14/pandoc-3.14-windows-x86_64.zip'; $$expected = '0144B96E8C7B023FD382EC5EF5BDC475E873F1019D6FA72502492DF2C9A94A3B'; $$zip = Join-Path $$env:TEMP 'sciencebatch-pandoc-3.14.zip'; $$extract = Join-Path $$env:TEMP ('sciencebatch-pandoc-extract-' + [guid]::NewGuid().ToString('N')); $$dest = Join-Path $$env:LOCALAPPDATA 'com.sciencebatch.editor\tools\pandoc'; try { Invoke-WebRequest -Uri $$url -OutFile $$zip -UseBasicParsing; $$actual = (Get-FileHash -Path $$zip -Algorithm SHA256).Hash.ToUpperInvariant(); if ($$actual -ne $$expected) { throw 'SHA-256 verification failed' }; New-Item -ItemType Directory -Force -Path $$extract | Out-Null; Expand-Archive -Path $$zip -DestinationPath $$extract -Force; $$exe = Get-ChildItem -Path $$extract -Filter 'pandoc.exe' -Recurse -File | Select-Object -First 1; if (-not $$exe) { throw 'pandoc.exe not found in archive' }; New-Item -ItemType Directory -Force -Path $$dest | Out-Null; Copy-Item -Path $$exe.FullName -Destination (Join-Path $$dest 'pandoc.exe') -Force; $$meta = @{ version = '3.14'; archiveSha256 = $$expected.ToLowerInvariant(); binarySizeBytes = $$exe.Length; sourceUrl = 'https://github.com/jgm/pandoc/releases/tag/3.14' } | ConvertTo-Json; Set-Content -Path (Join-Path $$dest 'metadata.json') -Value $$meta -Encoding UTF8 } finally { Remove-Item -Force -ErrorAction SilentlyContinue $$zip; if (Test-Path $$extract) { Remove-Item -Recurse -Force -ErrorAction SilentlyContinue $$extract } }"`
  Pop $0
  StrCmp $0 "0" pandoc_done
    MessageBox MB_OK|MB_ICONINFORMATION \
      "ScienceBatch was installed successfully, but optional Pandoc download did not complete.$\r$\n\
You can enable Word (.docx) export later from Settings -> Project Resources."

  pandoc_done:
!macroend
