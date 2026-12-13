param([string]$Output, [ValidateSet('win-x64','win-arm64')][string]$Runtime='win-x64')
# Both editions now ship together. Keep the existing Multi build entry point.
& (Join-Path $PSScriptRoot 'Publish.ps1') -Runtime $Runtime -Output $Output
