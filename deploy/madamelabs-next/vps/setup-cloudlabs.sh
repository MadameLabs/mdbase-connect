#!/usr/bin/env bash
# setup-cloudlabs.sh: muda a stack "mdbase next" do Labs para a Cloud Labs (VPS Contabo),
# com os mesmos dados, segredos e chaves, já na versão nova das imagens.
#
# Roda no Arthur-PC, que fala com as duas máquinas por SSH na tailnet (aliases `labs` e
# `cloudlabs`, ambos com sudo sem senha). Segredos e volumes passam por pipe, sem ir para
# o disco do Arthur-PC nem para a tela.
#
#   setup-cloudlabs.sh preparar   não toca a produção: imagens, .env, compose, túnel próprio
#                                 da Cloud Labs (sem DNS apontando para ele) e timer de backup
#                                 instalado, mas desligado. Pode rodar de novo.
#   setup-cloudlabs.sh trocar     janela de manutenção: para a stack no Labs, backup na hora,
#                                 copia os três volumes, sobe na Cloud Labs (as migrações rodam
#                                 no next-migrate), confere as contagens, vira o DNS de next.,
#                                 next-log. e mcp-next. para o túnel da Cloud Labs.
#   setup-cloudlabs.sh volta      DNS de volta para o túnel do Labs e a stack do Labs de pé.
#                                 O que foi escrito na Cloud Labs depois da troca não volta.
#
# Os daemons das quatro máquinas trocam à parte, depois do `trocar` (o protocolo mudou).
set -euo pipefail

TAG=${TAG:-0.9.6-mdbaselabs.1}
IMAGENS_LOCAL=${IMAGENS_LOCAL:-$HOME/.local/share/mdbase-next/imagens}
PROJETO=mdbase-next
DESTINO=/opt/mdbase-next
TUNEL_NOME=cloudlabs
HOSTS=(next.madamelabs.com.br next-log.madamelabs.com.br mcp-next.madamelabs.com.br)
PORTAS=(8800 8801 8802)
VOLUMES=(next-db next-tls next-log-objects)
SEGREDOS=(.env.db .env.log .env.mcp .env.servidor backup.key backup.sh)
CONTABO_ID=${CONTABO_ID:-203817568}
ESTADO=$HOME/.local/share/mdbase-next/cloudlabs
# Tabelas que a migração para a versão nova muda de propósito (ensaio de 2026-12-04).
MUDAM_NA_MIGRACAO='^(egress_bytes|schema_migrations)\b'

log() { printf '[setup-cloudlabs] %s\n' "$*"; }
falha() { printf '[setup-cloudlabs] FALHA: %s\n' "$*" >&2; exit 1; }
labs() { ssh -o BatchMode=yes labs "$@"; }
nuvem() { ssh -o BatchMode=yes cloudlabs "$@"; }
# docker compose do projeto, como root, na máquina dada (labs|nuvem).
dc_em() { local m=$1; shift; $m "sudo -n docker compose -p $PROJETO -f $DESTINO/compose.yml --project-directory $DESTINO $*"; }
mkdir -p "$ESTADO"; chmod 700 "$ESTADO"

CONTAGEM_SQL="SELECT table_name, (xpath('/row/c/text()', query_to_xml(format('select count(*) as c from %I.%I', table_schema, table_name), false, true, '')))[1]::text AS linhas FROM information_schema.tables WHERE table_schema='public' AND table_type='BASE TABLE' ORDER BY 1"
contar() { # contar labs|nuvem > arquivo
  local m=$1
  for b in mdbase_next mdbase_next_log mdbase_next_hosted mdbase_next_mcp; do
    echo "== $b"
    $m "sudo -n docker exec ${PROJETO}-next-db-1 psql -v ON_ERROR_STOP=1 -U mdbase_next -d $b -tAF \$'\\t' -c \"$CONTAGEM_SQL\""
  done
}

# DNS na Cloudflare: o token de DNS fica no Labs (/etc/doctor-labs/cloudflare.ini) e é usado lá.
dns_apontar() { # dns_apontar <id-do-tunel> host...
  local alvo="$1.cfargotunnel.com"; shift
  labs "sudo -n python3 -I - $alvo $*" <<'PY'
import json, sys, urllib.request
alvo, hosts = sys.argv[1], sys.argv[2:]
token = next(l.split("=", 1)[1].strip() for l in open("/etc/doctor-labs/cloudflare.ini") if l.startswith("dns_cloudflare_api_token"))
def cf(metodo, caminho, corpo=None):
    r = urllib.request.Request("https://api.cloudflare.com/client/v4" + caminho, method=metodo,
        data=json.dumps(corpo).encode() if corpo else None,
        headers={"Authorization": "Bearer " + token, "Content-Type": "application/json"})
    return json.load(urllib.request.urlopen(r, timeout=20))
zona = cf("GET", "/zones?name=madamelabs.com.br")["result"][0]["id"]
for h in hosts:
    regs = cf("GET", f"/zones/{zona}/dns_records?name={h}")["result"]
    if len(regs) != 1 or regs[0]["type"] != "CNAME":
        sys.exit(f"{h}: esperava 1 CNAME, veio {[(r['type'], r['content']) for r in regs]}")
    r = regs[0]
    if r["content"] == alvo:
        print(f"{h} já aponta para {alvo}"); continue
    cf("PATCH", f"/zones/{zona}/dns_records/{r['id']}", {"content": alvo, "proxied": True})
    print(f"{h}: {r['content']} -> {alvo}")
PY
}

tunel_labs() { labs "sudo -n awk '\$1==\"tunnel:\"{print \$2; exit}' /etc/cloudflared/config.yml" | tr -d "\"'"; }
tunel_nuvem() { labs "cloudflared tunnel list -o json 2>/dev/null" | python3 -I -c "import json,sys; print(next((t['id'] for t in json.load(sys.stdin) if t['name']=='$TUNEL_NOME' and str(t.get('deleted_at') or '0001').startswith('0001')), ''))"; }

checar_acesso() {
  labs 'sudo -n true' || falha "sem SSH/sudo no labs"
  nuvem 'sudo -n true' || falha "sem SSH/sudo na cloudlabs"
  [[ $(nuvem hostname) == cloudlabs ]] || falha "o alias cloudlabs não leva à Cloud Labs"
  log "acesso ok (labs e cloudlabs)"
}

# ----------------------------------------------------------------------------------- preparar
preparar() {
  checar_acesso

  log "1/6 imagens $TAG: envio, sha256 e docker load"
  nuvem "mkdir -p ~/mdbase-next/imagens"
  for n in server mcp log; do
    f=mdbase-next-$n-$TAG.tar.gz
    [[ -f $IMAGENS_LOCAL/$f && -f $IMAGENS_LOCAL/$f.sha256 ]] || falha "ausente: $IMAGENS_LOCAL/$f(.sha256)"
    (cd "$IMAGENS_LOCAL" && sha256sum -c --quiet "$f.sha256") || falha "sha256 local não confere: $f"
    if nuvem "sudo -n docker image inspect mdbase-next-$n:$TAG >/dev/null 2>&1"; then
      log "   mdbase-next-$n:$TAG já carregada"; continue
    fi
    rsync -a --partial "$IMAGENS_LOCAL/$f" "$IMAGENS_LOCAL/$f.sha256" cloudlabs:mdbase-next/imagens/
    nuvem "cd ~/mdbase-next/imagens && sha256sum -c --quiet $f.sha256 && gunzip -c $f | sudo -n docker load -q"
  done
  nuvem "sudo -n docker pull -q postgres:17-alpine@sha256:a77aa70e641402a21411b92b721c58d10f23b50ae5fdd2333efd22d166e1e5f7 >/dev/null"

  log "2/6 segredos do Labs para $DESTINO na Cloud Labs (0600, por pipe)"
  nuvem "sudo -n install -d -m 0711 -o root -g root $DESTINO"
  labs "sudo -n tar -C $DESTINO -cf - ${SEGREDOS[*]}" | nuvem "sudo -n tar -C $DESTINO --no-same-owner -xf - && sudo -n chown root:root ${SEGREDOS[*]/#/$DESTINO/} && sudo -n chmod 600 ${SEGREDOS[*]/#/$DESTINO/} && sudo -n chmod 700 $DESTINO/backup.sh"
  # O backup.sh do Labs lê o R2 do .env do Connect antigo, que não existe aqui: só as três
  # variáveis do R2 vão para um .env.backup próprio, e o backup.sh passa a ler dele.
  labs "sudo -n grep -E '^MDBASE_CONNECT_R2_(ACCESS_KEY_ID|SECRET_ACCESS_KEY|ENDPOINT)=' /opt/mdbase-connect/.env" \
    | nuvem "sudo -n tee $DESTINO/.env.backup >/dev/null && sudo -n chmod 600 $DESTINO/.env.backup && [ \$(sudo -n wc -l $DESTINO/.env.backup | cut -d\" \" -f1) -eq 3 ]" \
    || falha "credenciais do R2 não chegaram inteiras ao .env.backup"
  nuvem "sudo -n sed -i 's#^CONNECT_ENV=/opt/mdbase-connect/.env\$#CONNECT_ENV=$DESTINO/.env.backup#' $DESTINO/backup.sh && sudo -n grep -q '^CONNECT_ENV=$DESTINO/.env.backup\$' $DESTINO/backup.sh" \
    || falha "backup.sh não passou a ler o .env.backup"

  log "3/6 compose.yml do Labs, com as imagens $TAG e sem o provedor hosted (saiu na v0.2.8)"
  labs "sudo -n cat $DESTINO/compose.yml" | python3 -I -c '
import re, sys
tag = sys.argv[1]; s = sys.stdin.read()
s = re.sub(r"(image: mdbase-next-(server|log|mcp)):[^\s]+", lambda m: f"{m.group(1)}:{tag}", s)
# Anchor e serviço do provedor hosted: blocos inteiros, pela indentação.
s = re.sub(r"\nx-provider-image:.*?\n(?=\S)", "\n", s, flags=re.S)
s = re.sub(r"\n(  #[^\n]*\n)*  next-hosted-provider:\n.*?(?=\n  [a-z#][^\n]*\n|\n\S)", "\n", s, flags=re.S)
if "provider" in s.replace("hosted-provider-url", ""): sys.exit("ainda há menção ao provedor no compose: conferir à mão")
sys.stdout.write(s)' "$TAG" > "$ESTADO/compose.yml" || falha "compose.yml não pôde ser ajustado"
  grep -E 'image: mdbase-next' "$ESTADO/compose.yml" | sed 's/^/   /'
  nuvem "sudo -n tee $DESTINO/compose.yml >/dev/null && sudo -n chmod 644 $DESTINO/compose.yml" < "$ESTADO/compose.yml"
  dc_em nuvem config -q || falha "docker compose config recusou o compose.yml na Cloud Labs"

  log "4/6 timer de backup instalado, desligado até a troca"
  for u in mdbase-next-backup.service mdbase-next-backup.timer; do
    labs "sudo -n cat /etc/systemd/system/$u" | nuvem "sudo -n tee /etc/systemd/system/$u >/dev/null"
  done
  nuvem "sudo -n systemctl daemon-reload"

  log "5/6 túnel próprio '$TUNEL_NOME' (criado pela conta do mrlabs no Labs), sem DNS"
  id=$(tunel_nuvem)
  if [[ -z $id ]]; then
    labs "cloudflared tunnel create $TUNEL_NOME >/dev/null" || falha "não criou o túnel $TUNEL_NOME"
    id=$(tunel_nuvem)
  fi
  [[ -n $id ]] || falha "id do túnel $TUNEL_NOME não encontrado"
  echo "$id" > "$ESTADO/tunel-cloudlabs.id"
  tunel_labs > "$ESTADO/tunel-labs.id"; [[ -s $ESTADO/tunel-labs.id ]] || falha "túnel do Labs não encontrado"
  labs "cat ~/.cloudflared/$id.json" | nuvem "sudo -n install -d -m 0755 /etc/cloudflared && sudo -n tee /etc/cloudflared/$id.json >/dev/null && sudo -n chmod 600 /etc/cloudflared/$id.json"
  {
    echo "tunnel: $id"
    echo "credentials-file: /etc/cloudflared/$id.json"
    echo "ingress:"
    for i in "${!HOSTS[@]}"; do printf '  - hostname: %s\n    service: http://127.0.0.1:%s\n' "${HOSTS[$i]}" "${PORTAS[$i]}"; done
    echo "  - service: http_status:404"
  } | nuvem "sudo -n tee /etc/cloudflared/config.yml >/dev/null"
  nuvem "sudo -n cloudflared tunnel --config /etc/cloudflared/config.yml ingress validate >/dev/null" || falha "ingress inválido"
  nuvem "systemctl is-enabled cloudflared >/dev/null 2>&1 || sudo -n cloudflared service install >/dev/null 2>&1; sudo -n systemctl restart cloudflared && systemctl is-active cloudflared" >/dev/null \
    || falha "cloudflared não subiu na Cloud Labs"
  log "   túnel $id ativo; nenhum DNS aponta para ele ainda"

  log "6/6 conferência"
  nuvem "df -h / | tail -1; sudo -n docker images --format '{{.Repository}}:{{.Tag}}' | grep -E 'mdbase-next|postgres'; sudo -n ls $DESTINO" | sed 's/^/   /'
  log "preparo concluído. Produção intocada. Próximo: setup-cloudlabs.sh trocar (janela de manutenção)"
}

# ------------------------------------------------------------------------------------- trocar
trocar() {
  checar_acesso
  [[ -s $ESTADO/tunel-cloudlabs.id && -s $ESTADO/tunel-labs.id ]] || falha "rode 'preparar' antes"
  id_nuvem=$(cat "$ESTADO/tunel-cloudlabs.id")
  for n in server mcp log; do nuvem "sudo -n docker image inspect mdbase-next-$n:$TAG >/dev/null 2>&1" || falha "imagem $n ausente na Cloud Labs"; done
  if nuvem "sudo -n docker volume inspect ${PROJETO}_next-db >/dev/null 2>&1"; then
    falha "a Cloud Labs já tem o volume ${PROJETO}_next-db: troca já feita ou pela metade (conferir antes)"
  fi

  if command -v cntb >/dev/null; then
    log "0/8 snapshot da Cloud Labs na Contabo (ponto de volta da máquina)"
    cntb create snapshot "$CONTABO_ID" --name "antes-da-troca-$(date +%Y%m%d-%H%M)" >/dev/null 2>&1 \
      && log "   snapshot pedido" || log "   snapshot não pôde ser pedido (seguindo; a volta é pelo Labs)"
  fi

  log "1/8 Labs: servidor, MCP e log parados (o banco fica de pé para o backup)"
  dc_em labs stop next-server next-mcp next-log
  log "2/8 Labs: backup na hora (cifrado, para o R2) e contagem com a escrita parada"
  labs "sudo -n $DESTINO/backup.sh" || falha "backup.sh falhou no Labs: nada mudou na Cloud Labs; 'volta' religa o Labs"
  contar labs > "$ESTADO/contagem-labs.tsv"

  log "3/8 Labs: banco parado; volumes copiados para a Cloud Labs (${VOLUMES[*]})"
  dc_em labs stop next-db
  img_pg=postgres:17-alpine@sha256:a77aa70e641402a21411b92b721c58d10f23b50ae5fdd2333efd22d166e1e5f7
  for v in "${VOLUMES[@]}"; do
    nuvem "sudo -n docker volume create --label com.docker.compose.project=$PROJETO --label com.docker.compose.volume=$v ${PROJETO}_$v >/dev/null"
    labs "sudo -n docker run --rm --network none -v ${PROJETO}_$v:/v:ro --entrypoint tar $img_pg -C /v -czf - ." \
      | nuvem "sudo -n docker run --rm -i --network none -v ${PROJETO}_$v:/v --entrypoint tar $img_pg -C /v -xzpf -"
    log "   $v copiado"
  done

  log "4/8 Cloud Labs: stack de pé (next-migrate e next-mcp-migrate rodam as migrações)"
  dc_em nuvem up -d
  for _ in $(seq 1 60); do
    st=$(dc_em nuvem ps --format '{{.Service}}={{.Health}}' 2>/dev/null | grep -E '^(next-db|next-server|next-mcp)=' | grep -vc '=healthy' || true)
    [[ $st -eq 0 ]] && break; sleep 5
  done
  [[ ${st:-1} -eq 0 ]] || { dc_em nuvem ps; falha "serviços não ficaram healthy na Cloud Labs (DNS não foi mexido; 'volta' religa o Labs)"; }
  nuvem "curl -fsS -o /dev/null http://127.0.0.1:8800/ready && curl -fsS -o /dev/null http://127.0.0.1:8802/health" \
    || falha "next-server ou next-mcp não respondem localmente na Cloud Labs (DNS não foi mexido)"

  log "5/8 contagens: Labs (antes) × Cloud Labs (depois das migrações)"
  contar nuvem > "$ESTADO/contagem-cloudlabs.tsv"
  if ! diff <(grep -vE "$MUDAM_NA_MIGRACAO" "$ESTADO/contagem-labs.tsv") <(grep -vE "$MUDAM_NA_MIGRACAO" "$ESTADO/contagem-cloudlabs.tsv"); then
    falha "contagens diferem fora das tabelas da migração (DNS não foi mexido; 'volta' religa o Labs)"
  fi
  log "   iguais (fora egress_bytes e schema_migrations, que a migração muda)"

  log "6/8 DNS: ${HOSTS[*]} -> túnel da Cloud Labs"
  dns_apontar "$id_nuvem" "${HOSTS[@]}"

  log "7/8 conferência pública"
  for _ in $(seq 1 12); do curl -fsS -o /dev/null --max-time 10 https://next.madamelabs.com.br/ready && break; sleep 5; done
  for u in https://next.madamelabs.com.br/ready https://mcp-next.madamelabs.com.br/health; do
    printf '   %s %s\n' "$(curl -s -o /dev/null -w '%{http_code}' --max-time 15 "$u")" "$u"
  done

  log "8/8 backups: timer ligado na Cloud Labs, desligado no Labs (a stack do Labs fica parada, como volta)"
  nuvem "sudo -n systemctl enable --now mdbase-next-backup.timer >/dev/null"
  labs "sudo -n systemctl disable --now mdbase-next-backup.timer >/dev/null"
  log "troca concluída. Próximo: trocar os daemons das quatro máquinas e testar o MCP"
}

# -------------------------------------------------------------------------------------- volta
volta() {
  checar_acesso
  [[ -s $ESTADO/tunel-labs.id ]] || falha "id do túnel do Labs não registrado (rode 'preparar')"
  log "1/3 DNS de volta para o túnel do Labs"
  dns_apontar "$(cat "$ESTADO/tunel-labs.id")" "${HOSTS[@]}"
  log "2/3 Cloud Labs parada; Labs de pé"
  dc_em nuvem stop 2>/dev/null || true
  nuvem "sudo -n systemctl disable --now mdbase-next-backup.timer >/dev/null 2>&1" || true
  dc_em labs start next-db next-server next-log next-mcp
  labs "sudo -n systemctl enable --now mdbase-next-backup.timer >/dev/null"
  log "3/3 conferência"
  sleep 10
  printf '   %s next.madamelabs.com.br/ready\n' "$(curl -s -o /dev/null -w '%{http_code}' --max-time 15 https://next.madamelabs.com.br/ready)"
  log "volta concluída. O que foi escrito na Cloud Labs depois da troca não está no Labs."
}

case ${1:-} in
  preparar) preparar ;;
  trocar) trocar ;;
  volta) volta ;;
  *) falha "uso: setup-cloudlabs.sh preparar|trocar|volta" ;;
esac
