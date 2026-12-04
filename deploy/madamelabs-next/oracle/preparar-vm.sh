#!/usr/bin/env bash
# preparar-vm.sh: deixa a VM da Oracle (Ampere A1, Ubuntu 24.04 aarch64, Always Free)
# pronta para receber a stack "mdbase next". Não sobe a stack nem configura túnel ou
# Tailscale: só instala e prepara.
#
# Uso, do Arthur-PC:
#   ssh ubuntu@<ip-publico> 'sudo bash -s' < deploy/madamelabs-next/oracle/preparar-vm.sh
#
# Idempotente: pode rodar de novo. Faz:
#   1. confere arquitetura e sistema;
#   2. fuso de São Paulo e hostname;
#   3. atualiza o sistema e liga as atualizações de segurança automáticas;
#   4. swap de 4 GiB, se não houver (o build Rust e o das imagens usam muita memória);
#   5. Docker CE e Compose do repositório oficial, com rotação de log;
#   6. Tailscale e cloudflared dos repositórios oficiais, instalados e não configurados;
#   7. clone do fork MadameLabs/mdbase-connect (público) na branch da stack;
#   8. /opt/mdbase-next (root, 700) para compose, segredos e backups.
set -euo pipefail
export DEBIAN_FRONTEND=noninteractive

USUARIO=ubuntu
HOSTNAME_VM=madamelabs-oracle
FUSO=America/Sao_Paulo
REPO=https://github.com/MadameLabs/mdbase-connect.git
BRANCH=madamelabs/stack-next-v0.9.3
CLONE=/home/$USUARIO/repos/mdbase-connect
DESTINO=/opt/mdbase-next
SWAP=/swapfile
SWAP_GIB=4

log() { printf '[preparar-vm] %s\n' "$*"; }
falha() { printf '[preparar-vm] FALHA: %s\n' "$*" >&2; exit 1; }

[[ $EUID -eq 0 ]] || falha "rode como root (sudo bash -s)"
[[ $(uname -m) == aarch64 ]] || falha "esperava aarch64, veio $(uname -m)"
. /etc/os-release
[[ $ID == ubuntu && $VERSION_ID == 24.04 ]] || falha "esperava Ubuntu 24.04, veio $PRETTY_NAME"
id "$USUARIO" >/dev/null 2>&1 || falha "usuário $USUARIO não existe"

log "1/8 fuso $FUSO e hostname $HOSTNAME_VM"
timedatectl set-timezone "$FUSO"
hostnamectl set-hostname "$HOSTNAME_VM"

log "2/8 sistema atualizado e atualizações de segurança automáticas"
apt-get update -q
apt-get -q -y -o Dpkg::Options::=--force-confold full-upgrade
apt-get -q -y install ca-certificates curl gnupg git jq htop unattended-upgrades
cat > /etc/apt/apt.conf.d/20auto-upgrades <<'CONF'
APT::Periodic::Update-Package-Lists "1";
APT::Periodic::Unattended-Upgrade "1";
CONF

log "3/8 swap de ${SWAP_GIB} GiB"
if ! swapon --show=NAME --noheadings | grep -q .; then
  [[ -f $SWAP ]] || { fallocate -l "${SWAP_GIB}G" "$SWAP"; chmod 600 "$SWAP"; mkswap "$SWAP" >/dev/null; }
  swapon "$SWAP"
  grep -q "^$SWAP " /etc/fstab || echo "$SWAP none swap sw 0 0" >> /etc/fstab
else
  log "   já há swap, mantido"
fi

install -d -m 0755 /etc/apt/keyrings
CODENAME=$VERSION_CODENAME
ARCH=$(dpkg --print-architecture)

log "4/8 Docker CE e Compose (repositório oficial)"
if [[ ! -f /etc/apt/keyrings/docker.asc ]]; then
  curl -fsSL https://download.docker.com/linux/ubuntu/gpg -o /etc/apt/keyrings/docker.asc
  chmod a+r /etc/apt/keyrings/docker.asc
fi
echo "deb [arch=$ARCH signed-by=/etc/apt/keyrings/docker.asc] https://download.docker.com/linux/ubuntu $CODENAME stable" \
  > /etc/apt/sources.list.d/docker.list

log "5/8 Tailscale e cloudflared (repositórios oficiais)"
curl -fsSL "https://pkgs.tailscale.com/stable/ubuntu/$CODENAME.noarmor.gpg" -o /usr/share/keyrings/tailscale-archive-keyring.gpg
curl -fsSL "https://pkgs.tailscale.com/stable/ubuntu/$CODENAME.tailscale-keyring.list" -o /etc/apt/sources.list.d/tailscale.list
curl -fsSL https://pkg.cloudflare.com/cloudflare-main.gpg -o /usr/share/keyrings/cloudflare-main.gpg
echo "deb [signed-by=/usr/share/keyrings/cloudflare-main.gpg] https://pkg.cloudflare.com/cloudflared any main" \
  > /etc/apt/sources.list.d/cloudflared.list

apt-get update -q
apt-get -q -y install docker-ce docker-ce-cli containerd.io docker-buildx-plugin docker-compose-plugin tailscale cloudflared
install -d -m 0755 /etc/docker
if [[ ! -f /etc/docker/daemon.json ]]; then
  cat > /etc/docker/daemon.json <<'CONF'
{
  "log-driver": "json-file",
  "log-opts": { "max-size": "10m", "max-file": "3" }
}
CONF
  systemctl restart docker
fi
systemctl enable --now docker >/dev/null
usermod -aG docker "$USUARIO"
systemctl enable --now tailscaled >/dev/null

log "6/8 clone do fork na branch $BRANCH"
if [[ -d $CLONE/.git ]]; then
  sudo -u "$USUARIO" git -C "$CLONE" fetch -q origin "$BRANCH"
  sudo -u "$USUARIO" git -C "$CLONE" checkout -q "$BRANCH"
  sudo -u "$USUARIO" git -C "$CLONE" merge -q --ff-only "origin/$BRANCH"
else
  sudo -u "$USUARIO" mkdir -p "$(dirname "$CLONE")"
  sudo -u "$USUARIO" git clone -q --branch "$BRANCH" "$REPO" "$CLONE"
fi

log "7/8 $DESTINO (root, 700)"
install -d -m 0700 -o root -g root "$DESTINO"

log "8/8 conferência"
printf '   %-12s %s\n' \
  sistema "$PRETTY_NAME ($(uname -m))" \
  memória "$(free -h | awk '/^Mem:/{print $2}') + swap $(free -h | awk '/^Swap:/{print $2}')" \
  disco "$(df -h / | awk 'NR==2{print $4" livres de "$2}')" \
  docker "$(docker --version | cut -d' ' -f3 | tr -d ,) / compose $(docker compose version --short)" \
  tailscale "$(tailscale version | head -1)" \
  cloudflared "$(cloudflared --version 2>&1 | awk '{print $3}')" \
  clone "$(sudo -u "$USUARIO" git -C "$CLONE" log -1 --format='%h %s' | cut -c1-70)"

cat <<'FIM'

[preparar-vm] Pronto. Falta, à mão:
  1. Tailscale: sudo tailscale up --ssh --hostname madamelabs-oracle  (abre um link para aprovar na tailnet)
  2. Depois do Tailscale de pé, fechar a porta 22 pública na security list da Oracle.
  3. cloudflared: o túnel entra com a stack (próximo passo), não aqui.
FIM
