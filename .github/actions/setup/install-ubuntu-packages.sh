#!/usr/bin/env bash
set -euo pipefail

# These packages come from Ubuntu. The hosted runner also has unrelated vendor
# repositories that can return HTTP errors during an unrestricted APT update.
ubuntu_sources=/etc/apt/sources.list.d/ubuntu.sources
apt_options=(
  -o "Dir::Etc::sourcelist=$ubuntu_sources"
  -o 'Dir::Etc::sourceparts=-'
  -o 'Acquire::Retries=3'
)
sudo apt-get "${apt_options[@]}" update -qq
sudo apt-get "${apt_options[@]}" install -y -qq "$@"
