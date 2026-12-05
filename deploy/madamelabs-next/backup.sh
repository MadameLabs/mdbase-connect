#!/usr/bin/env bash
# backup.sh: pg_dump dos bancos da stack mdbase next, contagem exata por tabela e os objetos do
# serviço de log (volume next-log-objects), cifrado com gpg (AES-256) e enviado ao R2.
# Dump e contagem de cada banco saem da MESMA foto do Postgres (pg_export_snapshot + pg_dump
# --snapshot): com aparelhos sincronizando, contar depois do dump dava 1 linha a mais nas tabelas
# do log, e o restaurar-teste.sh acusava falha num backup íntegro.
# CONFERIR antes de confiar: escrito a partir da descrição em estado-atual-labs.md (item 8); o molde
# /opt/mdbase-connect/bin/backup é root e não pôde ser lido. Credenciais lidas por nome do .env do Connect; nenhum valor é impresso.
set -euo pipefail
umask 077

DESTINO=/opt/mdbase-next
PROJETO=mdbase-next
CONNECT_ENV=/opt/mdbase-connect/.env
R2_BUCKET=${MDBASE_NEXT_BACKUP_BUCKET:-mdbase-connect-backups}
R2_PREFIXO=mdbase-next
LOCAL=/var/backups/mdbase-next
CHAVE="$DESTINO/backup.key"

falha() { echo "backup: FALHA: $*" >&2; exit 1; }
le_env() { grep -E "^$1=" "$CONNECT_ENV" | tail -n1 | cut -d= -f2- | sed -e "s/^['\"]//" -e "s/['\"]\$//"; }

[[ -f $CONNECT_ENV ]] || falha "$CONNECT_ENV não existe"
R2_ID=$(le_env MDBASE_CONNECT_R2_ACCESS_KEY_ID)
[[ -n $R2_ID ]] || falha "variável MDBASE_CONNECT_R2_ACCESS_KEY_ID ausente em $CONNECT_ENV"
R2_SEGREDO=$(le_env MDBASE_CONNECT_R2_SECRET_ACCESS_KEY)
[[ -n $R2_SEGREDO ]] || falha "variável MDBASE_CONNECT_R2_SECRET_ACCESS_KEY ausente em $CONNECT_ENV"
R2_ENDPOINT=$(le_env MDBASE_CONNECT_R2_ENDPOINT)
[[ -n $R2_ENDPOINT ]] || falha "variável MDBASE_CONNECT_R2_ENDPOINT ausente em $CONNECT_ENV"
[[ -f $CHAVE ]] || falha "chave de cifragem ausente: $CHAVE"

TMP=$(mktemp -d)
trap 'jobs -p | xargs -r kill 2>/dev/null; rm -rf "$TMP"' EXIT
mkdir -p "$LOCAL"
stamp=$(date -u +%Y%m%dT%H%M%SZ)
nome="mdbase-next-$stamp.tar.gz.gpg"

cd "$DESTINO"
dc() { docker compose -p "$PROJETO" -f compose.yml --project-directory "$DESTINO" "$@"; }

# Bancos opcionais (provedor hosted, gateway MCP): só entram se existirem, para a falta de um
# não derrubar o backup dos principais.
BANCOS=(mdbase_next mdbase_next_log)
for opcional in mdbase_next_hosted mdbase_next_mcp; do
  if [ "$(dc exec -T next-db psql -U mdbase_next -d mdbase_next -tAc "SELECT 1 FROM pg_database WHERE datname='$opcional'")" = 1 ]; then
    BANCOS+=("$opcional")
  else
    echo "aviso: banco $opcional ausente; backup sem ele" >&2
  fi
done

# Contagem exata por tabela (SELECT count(*) real, via query_to_xml), como no backup do Connect.
CONTAGEM_SQL="SELECT table_name, (xpath('/row/c/text()', query_to_xml(format('select count(*) as c from %I.%I', table_schema, table_name), false, true, '')))[1]::text AS linhas FROM information_schema.tables WHERE table_schema='public' AND table_type='BASE TABLE' ORDER BY 1"

# Uma sessão segura aberta uma transação REPEATABLE READ e exporta a foto dela; o pg_dump e a
# contagem importam a mesma foto. A foto só vale enquanto a sessão segura estiver aberta.
segura() {
  local banco=$1
  FIFO="$TMP/segura.$banco"; SAIDA="$TMP/foto.$banco"
  mkfifo "$FIFO"
  dc exec -T next-db psql -X -q -v ON_ERROR_STOP=1 -tA -U mdbase_next -d "$banco" < "$FIFO" > "$SAIDA" 2>&1 &
  SEGURA_PID=$!
  exec {SEGURA_FD}>"$FIFO"
  printf '%s\n' 'BEGIN ISOLATION LEVEL REPEATABLE READ READ ONLY;' 'SELECT pg_export_snapshot();' >&"$SEGURA_FD"
  for _ in $(seq 1 600); do [[ -s $SAIDA ]] && break; sleep 0.1; done
  FOTO=$(head -n1 "$SAIDA")
  [[ $FOTO =~ ^[0-9A-F]+-[0-9A-F]+-[0-9]+$ ]] || falha "não exportou a foto de $banco: $(head -c 200 "$SAIDA")"
}
solta() {
  printf 'COMMIT;\n' >&"$SEGURA_FD"
  exec {SEGURA_FD}>&-
  wait "$SEGURA_PID" || falha "a sessão que segurava a foto terminou com erro: $(head -c 200 "$SAIDA")"
}

: > "$TMP/contagem.tsv"
for banco in "${BANCOS[@]}"; do
  segura "$banco"
  dc exec -T next-db pg_dump -Fc --snapshot="$FOTO" -U mdbase_next -d "$banco" > "$TMP/$banco.dump" \
    || falha "pg_dump de $banco falhou"
  { echo "== $banco"
    dc exec -T next-db psql -X -q -v ON_ERROR_STOP=1 -U mdbase_next -d "$banco" -tAF $'\t' \
      -c 'BEGIN ISOLATION LEVEL REPEATABLE READ READ ONLY' -c "SET TRANSACTION SNAPSHOT '$FOTO'" \
      -c "$CONTAGEM_SQL" -c 'COMMIT'
  } >> "$TMP/contagem.tsv" || falha "contagem de $banco falhou"
  solta
done

# Objetos do serviço de log, copiados depois das fotos, com o mesmo Postgres fixado (tem tar) e o
# volume só para leitura. Com o next-log rodando a cópia não é exata (ele grava e, no gc e na
# compactação, apaga objetos); na troca de máquina ele está parado. log-objects.txt diz quantos
# arquivos foram, para o restaurar-teste.sh conferir.
EXTRAS=()
VOLUME=$(docker volume ls -q --filter "label=com.docker.compose.project=$PROJETO" --filter label=com.docker.compose.volume=next-log-objects)
if [[ -n $VOLUME ]]; then
  IMAGEM_DB=$(docker inspect -f '{{.Config.Image}}' "$(dc ps -q next-db)")
  docker run --rm --network none -v "$VOLUME":/objetos:ro --entrypoint tar "$IMAGEM_DB" -C /objetos -cf - . \
    > "$TMP/log-objects.tar" || falha "cópia dos objetos do log falhou"
  printf 'arquivos %s\nbytes %s\n' "$(tar -tvf "$TMP/log-objects.tar" | grep -c '^-')" \
    "$(tar -tvf "$TMP/log-objects.tar" | awk '/^-/{s+=$3} END{print s+0}')" > "$TMP/log-objects.txt"
  EXTRAS=(log-objects.tar log-objects.txt)
else
  echo "aviso: volume next-log-objects ausente; backup sem os objetos do log" >&2
fi

tar -C "$TMP" -czf - $(printf '%s.dump ' "${BANCOS[@]}") contagem.tsv "${EXTRAS[@]}" \
  | gpg --batch --yes --pinentry-mode loopback --passphrase-file "$CHAVE" \
        --symmetric --cipher-algo AES256 --output "$LOCAL/$nome"

# Envio ao R2 com SigV4; a credencial vai por arquivo de configuração do curl, não na linha de comando.
printf 'user = "%s:%s"\n' "$R2_ID" "$R2_SEGREDO" > "$TMP/curl.cfg"
curl -fsS --aws-sigv4 "aws:amz:auto:s3" -K "$TMP/curl.cfg" \
  -T "$LOCAL/$nome" -o /dev/null \
  "$R2_ENDPOINT/$R2_BUCKET/$R2_PREFIXO/$nome" || falha "envio ao R2 falhou (o arquivo local fica em $LOCAL/$nome)"

date -u +%Y-%m-%dT%H:%M:%SZ > "$LOCAL/.ultimo-sucesso"
find "$LOCAL" -type f -name 'mdbase-next-*.tar.gz.gpg' -mtime +7 -delete
echo "backup $nome enviado a $R2_BUCKET/$R2_PREFIXO"
