# Tests, builds, publishes and signs one module. Only on the Windows profile that keeps the signing key.
# Example: pwsh -File tools/publish-module.ps1 -Id icons -Version 1.0.0
param(
 [Parameter(Mandatory)][ValidatePattern('^[a-z]([a-z0-9-]{0,30}[a-z0-9])?$')][string]$Id,
 [Parameter(Mandatory)][ValidatePattern('^(0|[1-9][0-9]{0,4})\.(0|[1-9][0-9]{0,4})\.(0|[1-9][0-9]{0,4})$')][string]$Version
)
$ErrorActionPreference='Stop'
Set-Location (Split-Path -Parent $PSScriptRoot)
if((git branch --show-current) -ne 'main' -or (git status --porcelain)){throw 'Use clean committed main'}
git fetch origin main
if($LASTEXITCODE -or (git rev-parse HEAD) -ne (git rev-parse origin/main)){throw 'Source not synchronized'}
$texts=(Get-Content -Raw -Encoding utf8 modules.json | ConvertFrom-Json).$Id
if(-not $texts -or $texts.name.Count -ne 2 -or $texts.about.Count -ne 2){throw "Add the texts of $Id to modules.json"}
$fields=@($texts.name)+@($texts.about)
if($fields | Where-Object {$_ -match '[|\r\n]' -or -not $_}){throw 'Texts cannot be empty or have | or line breaks'}
if(($texts.name | Where-Object {$_.Length -gt 20}) -or ($texts.about | Where-Object {$_.Length -gt 120})){throw 'Name: 20 characters. Description: 120'}
$utf8=[Text.UTF8Encoding]::new($false)
$catalog=Join-Path $PWD "catalog\v2\$Id.txt"
$format=[System.Security.Cryptography.DSASignatureFormat]::IeeeP1363FixedFieldConcatenation
$sha=[System.Security.Cryptography.HashAlgorithmName]::SHA256
$provider=[System.Security.Cryptography.CngProvider]::MicrosoftSoftwareKeyStorageProvider
$key=[System.Security.Cryptography.CngKey]::Open('TaskmonModuleCatalogSigningP256-v1',$provider)
$signer=[System.Security.Cryptography.ECDsaCng]::new($key)
try {
 $expected=[IO.File]::ReadAllBytes((Join-Path $PWD 'catalog\public-key.bin'))
 $public=$key.Export([System.Security.Cryptography.CngKeyBlobFormat]::EccPublicBlob)
 if([Convert]::ToHexString($public) -ne [Convert]::ToHexString($expected)){throw 'Signing identity does not match'}
 if(Test-Path -LiteralPath $catalog){
  $lines=[IO.File]::ReadAllLines($catalog,$utf8)
  if(-not $signer.VerifyData($utf8.GetBytes($lines[0]),[Convert]::FromHexString($lines[1]),$sha,$format)){throw 'Existing card invalid'}
  if([version]$Version -le [version]$lines[0].Split(' ')[2]){throw 'Version must increase'}
 }
 $cargo=(Get-Command cargo -ErrorAction SilentlyContinue).Source
 if(-not $cargo){$cargo=Join-Path $HOME '.cargo\bin\cargo.exe'}
 & $cargo test --locked
 if($LASTEXITCODE){throw 'Tests failed'}
 & $cargo build --release --locked --bin "taskmon-module-$Id"
 if($LASTEXITCODE){throw 'Build failed'}
 $bin=Join-Path $PWD "target\release\taskmon-module-$Id.exe"
 $bytes=[IO.File]::ReadAllBytes($bin)
 if($bytes.Length -gt 8MB){throw 'taskmon accepts modules up to 8 MB'}
 if([Text.Encoding]::ASCII.GetString($bytes) -match 'VCRUNTIME140|api-ms-win-crt'){throw 'It needs the Visual C++ runtime'}
 $asset=Join-Path $PWD "target\release\taskmon-module-$Id-v$Version-windows-x64.exe"
 Copy-Item -LiteralPath $bin -Destination $asset -Force
 $hash=(Get-FileHash -LiteralPath $asset -Algorithm SHA256).Hash.ToLowerInvariant()
 $tag="$Id-v$Version"
 gh release create $tag $asset --target (git rev-parse HEAD) --title "$($texts.name[0]) module v$Version" --notes "$($texts.about[0]). For taskmon 0.8.0 or later: install it from its Settings." --latest=false
 if($LASTEXITCODE){throw 'Release failed; the card has not changed'}
 $check=Join-Path $PWD "target\verify-$tag"
 New-Item -ItemType Directory -Path $check -Force | Out-Null
 gh release download $tag --pattern ([IO.Path]::GetFileName($asset)) --dir $check --clobber
 if($LASTEXITCODE -or (Get-FileHash -LiteralPath (Join-Path $check ([IO.Path]::GetFileName($asset)))).Hash.ToLowerInvariant() -ne $hash){throw 'Uploaded bytes do not match'}
 $line="TASKMON-CATALOG/2 $Id $Version $hash $($fields -join '|')"
 $signature=[Convert]::ToHexString($signer.SignData($utf8.GetBytes($line),$sha,$format)).ToLowerInvariant()
 New-Item -ItemType Directory -Path (Split-Path $catalog) -Force | Out-Null
 [IO.File]::WriteAllText($catalog,"$line`n$signature`n",$utf8)
 if((Get-Item $catalog).Length -gt 1024){throw 'The card is too long'}
 git add -- "catalog/v2/$Id.txt"
 if($LASTEXITCODE){throw 'Stage card failed'}
 git commit -m "Publish signed $tag card"
 if($LASTEXITCODE){throw 'Card commit failed'}
 git push origin main
 if($LASTEXITCODE){throw 'Card push failed'}
} finally {$signer.Dispose();$key.Dispose()}
