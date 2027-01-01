#requires -Version 7.3
[CmdletBinding(DefaultParameterSetName='Release')]
param(
    [Parameter(Mandatory, ParameterSetName='Preview')]
    [switch]$Preview,
    [Parameter(Mandatory, ParameterSetName='Release')]
    [ValidatePattern('^\d+\.\d+\.\d+$')]
    [string]$Version
)

$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true
Push-Location (Join-Path $PSScriptRoot '../../../..')
try {
    $metadata = cargo metadata --format-version 1 --no-deps --locked | ConvertFrom-Json
    $package = $metadata.packages | Where-Object name -eq 'floatkey'
    if (@($package).Count -ne 1) { throw '找不到唯一的 floatkey 工程。' }
    if ($Preview) { $Version = $package.version }
    if ($Version -notmatch '^\d+\.\d+\.\d+$') { throw '请使用 X.Y.Z 稳定版版本号。' }
    if ($package.version -cne $Version) { throw "Cargo.toml 版本为 $($package.version)，目标为 $Version。" }

    $log = (Get-Content -LiteralPath CHANGELOG.md -Raw -Encoding utf8).Replace("`r`n", "`n")
    $sections = $log -csplit '(?m)^## '
    $header = if ($Preview) { '^未发布\n' } else { '^v' + [regex]::Escape($Version) + ' - \d{4}-\d{2}-\d{2}\n' }
    $entries = @($sections | Where-Object { $_ -cmatch $header })
    if ($entries.Count -ne 1) { throw "CHANGELOG.md 中需要唯一的目标章节。预览读取未发布，正式打包读取 v$Version 及日期。" }
    $changes = ($entries[0] -split "`n", 2)[1].Trim()
    if ($changes -notmatch '(?m)^- \S') { throw '更新日志没有实际变更条目。' }

    cargo fmt --check
    cargo clippy --release --locked --all-targets -- -D warnings
    cargo test --release --locked
    $artifacts = cargo build --release --locked --bin floatkey --message-format=json-render-diagnostics |
        ForEach-Object { $_ | ConvertFrom-Json } |
        Where-Object { $_.reason -eq 'compiler-artifact' -and $_.target.name -eq 'floatkey' -and $_.executable }
    $binary = $artifacts.executable
    if (!$binary -or [IO.Path]::GetExtension($binary) -ine '.exe') { throw '未生成 Windows EXE。' }
    $bytes = [IO.File]::ReadAllBytes($binary)
    $pe = [BitConverter]::ToInt32($bytes, 60)
    if ([BitConverter]::ToUInt32($bytes,$pe) -ne 0x4550 -or [BitConverter]::ToUInt16($bytes,$pe+4) -ne 0x8664) {
        throw '发布文件必须是 Windows x64。'
    }

    $folder = if ($Preview) { "preview-$Version" } else { "v$Version" }
    $out = New-Item -ItemType Directory -Path "target/publish/$folder" -Force
    $exe = Join-Path $out.FullName 'FloatKey.exe'
    [IO.File]::WriteAllBytes($exe,$bytes)
    $hash = (Get-FileHash -LiteralPath $exe -Algorithm SHA256).Hash.ToLowerInvariant()
    Set-Content -LiteralPath "$exe.sha256" -Value "$hash  FloatKey.exe" -Encoding ascii

    $repo = 'https://github.com/linxkon/FloatKey'
    $ref = if ($Preview) { 'main' } else { "v$Version" }
    $notes = @(
        '**Windows 10 / 11 x64** · 单文件免安装'
        ''
        '在 Assets 下载 **FloatKey.exe**，在被控 Windows 桌面中双击运行。升级前先关闭编辑器并在设置中退出旧版。布局编辑器需要 WebView2 Runtime。'
        ''
        $changes
        ''
        "[使用指南]($repo/blob/$ref/docs/guide.md) · [完整更新日志]($repo/blob/$ref/CHANGELOG.md)"
        ''
        "SHA-256  ``$hash``"
    )
    if ((Get-AuthenticodeSignature -LiteralPath $exe).Status -eq 'NotSigned') {
        $notes += @('', '此 EXE 未做代码签名。')
    }
    $notes | Set-Content -LiteralPath (Join-Path $out.FullName 'release.md') -Encoding utf8
    Write-Host "v$Version | $($out.FullName) | SHA-256 $hash"
} finally {
    Pop-Location
}
