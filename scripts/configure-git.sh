#!/usr/bin/env sh
set -eu

git config --local user.name "gabrielhalsya"
git config --local user.email "gabrielm1603@gmail.com"

printf 'Git identity configured for this repository:\n'
git config --local --get user.name
git config --local --get user.email
