param(
 [Parameter(Mandatory)][ValidateSet('disk','network')][string]$Kind,
 [Parameter(Mandatory)][ValidatePattern('^(0|[1-9][0-9]{0,4})\.(0|[1-9][0-9]{0,4})\.(0|[1-9][0-9]{0,4})$')][string]$Version
)
$ErrorActionPreference='Stop'
Set-Location (Split-Path -Parent $PSScriptRoot)
if((git branch --show-current) -ne 'main' -or (git status --porcelain)){throw 'Use clean committed main'}
git fetch origin main
if($LASTEXITCODE -or (git rev-parse HEAD) -ne (git rev-parse origin/main)){throw 'Source not synchronized'}
$catalog=Join-Path $PWD "catalog\$Kind.txt"
$lines=[IO.File]::ReadAllLines($catalog)
$fields=$lines[0].Split(' ')
if($fields.Length -ne 4 -or $fields[0] -ne 'TASKMON-CATALOG/1' -or $fields[1] -ne $Kind -or [version]$Version -le [version]$fields[2]){throw 'Version must increase within protocol 1'}
$provider=[System.Security.Cryptography.CngProvider]::MicrosoftSoftwareKeyStorageProvider
$key=[System.Security.Cryptography.CngKey]::Open('TaskmonModuleCatalogSigningP256-v1',$provider)
$signer=[System.Security.Cryptography.ECDsaCng]::new($key)
try {
 $expected=[IO.File]::ReadAllBytes((Join-Path $PWD 'catalog\public-key.bin'))
 $public=$key.Export([System.Security.Cryptography.CngKeyBlobFormat]::EccPublicBlob)
 if([Convert]::ToHexString($public) -ne [Convert]::ToHexString($expected)){throw 'Signing identity does not match'}
 if(-not $signer.VerifyData([Text.Encoding]::ASCII.GetBytes($lines[0]),[Convert]::FromHexString($lines[1]),[System.Security.Cryptography.HashAlgorithmName]::SHA256,[System.Security.Cryptography.DSASignatureFormat]::IeeeP1363FixedFieldConcatenation)){throw 'Existing catalog invalid'}
 $cargo=(Get-Command cargo -ErrorAction SilentlyContinue).Source
 if(-not $cargo){$cargo=Join-Path $HOME '.cargo\bin\cargo.exe'}
 & $cargo test --locked
 if($LASTEXITCODE){throw 'Tests failed'}
 & $cargo build --release --locked --bin "taskmon-module-$Kind"
 if($LASTEXITCODE){throw 'Build failed'}
 $bin=Join-Path $PWD "target\release\taskmon-module-$Kind.exe"
 & $bin --once
 if($LASTEXITCODE){throw 'Collector smoke failed'}
 $asset=Join-Path $PWD "target\release\taskmon-module-$Kind-v$Version-windows-x64.exe"
 Copy-Item -LiteralPath $bin -Destination $asset
 $hash=(Get-FileHash -LiteralPath $asset -Algorithm SHA256).Hash.ToLowerInvariant()
 $tag="$Kind-v$Version"
 gh release create $tag $asset --target (git rev-parse HEAD) --title "Task Monitor $Kind module v$Version" --notes 'Protocol 1. Optional read-only Windows x64 collector.' --latest=false
 if($LASTEXITCODE){throw 'Release failed; existing catalog unchanged'}
 $check=Join-Path $PWD "target\verify-$tag"
 New-Item -ItemType Directory -Path $check -ErrorAction Stop | Out-Null
 gh release download $tag --pattern ([IO.Path]::GetFileName($asset)) --dir $check
 if($LASTEXITCODE -or (Get-FileHash -LiteralPath (Join-Path $check ([IO.Path]::GetFileName($asset)))).Hash.ToLowerInvariant() -ne $hash){throw 'Uploaded bytes do not match'}
 $line="TASKMON-CATALOG/1 $Kind $Version $hash"
 $sig=$signer.SignData([Text.Encoding]::ASCII.GetBytes($line),[System.Security.Cryptography.HashAlgorithmName]::SHA256,[System.Security.Cryptography.DSASignatureFormat]::IeeeP1363FixedFieldConcatenation)
 [IO.File]::WriteAllText($catalog,$line+[char]10+[Convert]::ToHexString($sig).ToLowerInvariant()+[char]10,[Text.Encoding]::ASCII)
 git add -- "catalog/$Kind.txt"
 if($LASTEXITCODE){throw 'Stage catalog failed'}
 git commit -m "Publish signed $tag catalog"
 if($LASTEXITCODE){throw 'Catalog commit failed'}
 git push origin main
 if($LASTEXITCODE){throw 'Catalog push failed'}
} finally {$signer.Dispose();$key.Dispose()}

