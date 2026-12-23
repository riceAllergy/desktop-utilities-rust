$ErrorActionPreference = 'Stop'

git config --local user.name "gabrielhalsya"
git config --local user.email "gabrielm1603@gmail.com"

Write-Host "Git identity configured for this repository:"
git config --local --get user.name
git config --local --get user.email
