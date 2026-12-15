#!/usr/bin/env bash
# Grid search sur les lois : lance la simulation pour chaque combinaison de lois
# activées / désactivées, sur plusieurs graines, et garde tout dans un dossier.
#
# Usage (depuis n'importe où, avec Git Bash sous Windows) :
#   ./grid_search.sh                          # toutes les combinaisons, graines 1 2 3
#   SEEDS="42" JOBS=6 ./grid_search.sh        # une graine, 6 runs en parallèle
#   ALWAYS_ON="dividende national" ./grid_search.sh   # loi jamais désactivée
#   ALWAYS_OFF="TVA,allocation chômage" ./grid_search.sh
#   DRY_RUN=1 ./grid_search.sh                # prépare les fichiers sans rien lancer
#   OUT=logs/grid_search/20261214_153000 ./grid_search.sh   # reprend un grid interrompu
#
# Variables :
#   LAWS        catalogue des lois          (laws/grid_search/laws.yaml)
#   LOG_PLAN    colonnes du CSV de chaque run (laws/grid_search/log.yaml)
#   SEEDS       graines, séparées par des espaces ("1 2 3")
#   JOBS        runs en parallèle            (10)
#   OUT         dossier de sortie            (logs/grid_search/<date>_<heure>)
#   ALWAYS_ON, ALWAYS_OFF   noms de lois séparés par des virgules, exclus du grid
#   DRY_RUN=1   génère les fichiers de lois et la liste des runs, sans lancer
#
# Ce qui est écrit dans OUT :
#   laws_index.csv           position de chaque loi dans le masque
#   runs/<masque>/laws.yaml  le fichier de lois de la combinaison (1 = loi active,
#                            dans l'ordre du catalogue : 10110... )
#   runs/<masque>/active.txt les lois actives, en clair
#   runs/<masque>/seed_<g>/  stdout.txt (sortie console), le CSV du log, result.csv
#   summary.csv              une ligne par combinaison et par graine
#
# Un run déjà terminé (result.csv présent) n'est pas relancé : relancer le script
# avec le même OUT reprend là où il s'était arrêté.

set -euo pipefail
cd "$(dirname "$0")"

LAWS=${LAWS:-laws/grid_search/laws.yaml}
LOG_PLAN=${LOG_PLAN:-laws/grid_search/log.yaml}
SEEDS=${SEEDS:-"1 2 3"}
JOBS=${JOBS:-10}
OUT=${OUT:-logs/grid_search/$(date +%Y%m%d_%H%M%S)}
ALWAYS_ON=${ALWAYS_ON:-}
ALWAYS_OFF=${ALWAYS_OFF:-}
DRY_RUN=${DRY_RUN:-0}

# Quand la TVA est active, l'aide alimentaire compare l'épargne au prix taxé
TVA_LAW="TVA"
AID_CONDITION="target.savings < price.bread"
AID_CONDITION_TVA="target.savings < price.bread * 1.055"

# Le temps d'un siècle, pour l'estimation affichée au départ
SECONDS_PER_RUN=75 # mesuré avec le log mensuel et 2 runs en parallèle

fail() { echo "grid_search: $*" >&2; exit 1; }

[[ -f "$LAWS" ]] || fail "catalogue introuvable : $LAWS"
[[ -f "$LOG_PLAN" ]] || fail "fichier de log introuvable : $LOG_PLAN"

# --- 1. Découper le catalogue en lois ------------------------------------------
# Chaque ligne « - law: » ouvre une loi. Les commentaires juste au-dessus d'une loi
# lui appartiennent ; une ligne vide les sépare de ce qui précède.
names=()
blocks=()
pending=""
current=-1
while IFS= read -r line || [[ -n "$line" ]]; do
    if [[ "$line" =~ ^-[[:space:]]+law:[[:space:]]*(.*)$ ]]; then
        name="${BASH_REMATCH[1]}"
        name="${name%"${name##*[![:space:]]}"}" # espaces de fin
        name="${name#\"}"; name="${name%\"}"
        current=${#names[@]}
        names+=("$name")
        blocks+=("$pending$line"$'\n')
        pending=""
    elif [[ -z "${line//[[:space:]]/}" ]]; then
        pending="" # une ligne vide détache les commentaires de la loi suivante
        if (( current >= 0 )); then blocks[current]+=$'\n'; fi
    elif [[ "$line" =~ ^[[:space:]]*# ]]; then
        pending+="$line"$'\n'
    else
        (( current >= 0 )) || fail "$LAWS : ligne avant la première loi : $line"
        blocks[current]+="$pending$line"$'\n'
        pending=""
    fi
done < "$LAWS"

n=${#names[@]}
(( n > 0 )) || fail "aucune loi dans $LAWS"
(( n <= 16 )) || fail "$n lois : 2^$n combinaisons, c'est trop (ALWAYS_ON / ALWAYS_OFF ?)"

# --- 2. Lois fixées --------------------------------------------------------------
# fixed[i] : 1 (toujours active), 0 (toujours absente) ou vide (dans le grid)
fixed=()
for ((i = 0; i < n; i++)); do fixed+=(""); done

fix_laws() { # $1 : liste de noms séparés par des virgules, $2 : 0 ou 1
    local list="$1" value="$2" wanted found i
    [[ -z "$list" ]] && return
    IFS=',' read -ra wanted <<< "$list"
    for w in "${wanted[@]}"; do
        w="${w#"${w%%[![:space:]]*}"}"; w="${w%"${w##*[![:space:]]}"}"
        [[ -z "$w" ]] && continue
        found=0
        for ((i = 0; i < n; i++)); do
            if [[ "${names[i]}" == "$w" ]]; then
                [[ -n "${fixed[i]}" ]] && fail "« $w » est à la fois dans ALWAYS_ON et ALWAYS_OFF"
                fixed[i]=$value
                found=1
            fi
        done
        (( found )) || fail "loi inconnue : « $w » (lois : $(IFS=,; echo "${names[*]}"))"
    done
}
fix_laws "$ALWAYS_ON" 1
fix_laws "$ALWAYS_OFF" 0

tva_index=-1
for ((i = 0; i < n; i++)); do
    [[ "${names[i]}" == "$TVA_LAW" ]] && tva_index=$i
done

# --- 3. Générer les fichiers de lois -------------------------------------------
mkdir -p "$OUT/runs"
{
    echo "position,law,fixed"
    for ((i = 0; i < n; i++)); do echo "$((i + 1)),${names[i]},${fixed[i]}"; done
} > "$OUT/laws_index.csv"

masks=()
aid_patched=0
for ((m = 0; m < (1 << n); m++)); do
    mask=""
    skip=0
    for ((i = 0; i < n; i++)); do
        bit=$(( (m >> (n - 1 - i)) & 1 ))
        if [[ -n "${fixed[i]}" && "${fixed[i]}" != "$bit" ]]; then skip=1; break; fi
        mask+=$bit
    done
    (( skip )) && continue
    masks+=("$mask")

    dir="$OUT/runs/$mask"
    [[ -f "$dir/laws.yaml" ]] && continue # reprise : déjà généré
    mkdir -p "$dir"

    content="# Grid search, combinaison $mask (généré depuis $LAWS)"$'\n\n'
    active=""
    for ((i = 0; i < n; i++)); do
        [[ "${mask:i:1}" == 1 ]] || continue
        content+="${blocks[i]}"
        active+="${names[i]}"$'\n'
    done
    if [[ -z "$active" ]]; then
        content+="[]"$'\n'
    elif (( tva_index >= 0 )) && [[ "${mask:tva_index:1}" == 1 ]]; then
        patched="${content//"$AID_CONDITION"$'\n'/"$AID_CONDITION_TVA"$'\n'}"
        [[ "$patched" != "$content" ]] && aid_patched=1
        content="$patched"
    fi
    printf '%s' "$content" > "$dir/laws.yaml"
    printf '%s' "$active" > "$dir/active.txt"
done

runs=$(( ${#masks[@]} * $(wc -w <<< "$SEEDS") ))
echo "Lois ($n) :"
for ((i = 0; i < n; i++)); do
    case "${fixed[i]}" in
        1) state="toujours active" ;;
        0) state="toujours absente" ;;
        *) state="dans le grid" ;;
    esac
    printf '  %2d. %-28s %s\n' "$((i + 1))" "${names[i]}" "$state"
done
echo "${#masks[@]} combinaisons x graines ($SEEDS) = $runs runs, $JOBS en parallèle"
echo "Durée estimée : ~$(( runs * SECONDS_PER_RUN / JOBS / 60 )) min (≈${SECONDS_PER_RUN} s par run)"
echo "Sortie : $OUT"
if (( tva_index >= 0 && aid_patched == 0 )); then
    echo "Attention : la condition « $AID_CONDITION » de l'aide alimentaire est introuvable,"
    echo "            la TVA est testée sans la correction de l'aide alimentaire."
fi

# La liste des runs : un masque et une graine par ligne
tasks="$OUT/tasks.txt"
: > "$tasks"
for mask in "${masks[@]}"; do
    for seed in $SEEDS; do echo "$mask $seed" >> "$tasks"; done
done

if [[ "$DRY_RUN" == 1 ]]; then
    echo "DRY_RUN : fichiers prêts dans $OUT, rien n'a été lancé."
    exit 0
fi

# --- 4. Compiler -----------------------------------------------------------------
cargo build --release -q
BIN=target/release/rust_supply
[[ -x "$BIN.exe" ]] && BIN="$BIN.exe"
[[ -x "$BIN" ]] || fail "binaire introuvable : $BIN"

# --- 5. Lancer -------------------------------------------------------------------
# Un run : la simulation dans son dossier, puis une ligne de résultat (result.csv).
run_one() {
    local mask="$1" seed="$2"
    local dir="$OUT/runs/$mask/seed_$seed"
    [[ -f "$dir/result.csv" ]] && return 0
    mkdir -p "$dir"
    cp "$LOG_PLAN" "$dir/log.yaml" # le CSV s'écrit à côté du fichier de log

    local start=$SECONDS code=0
    "$BIN" "$OUT/runs/$mask/laws.yaml" "$seed" "$dir/log.yaml" > "$dir/stdout.txt" 2>&1 || code=$?
    local elapsed=$(( SECONDS - start ))

    # Sommes sur le CSV (il couvre aussi une dernière année écourtée)
    local csv sums=""
    csv=$(ls "$dir"/*.csv 2>/dev/null | head -n 1 || true)
    if [[ -n "$csv" ]]; then
        sums=$(awk -F, '
            NR == 1 { for (i = 1; i <= NF; i++) col[$i] = i; next }
            { b += $col["births"]; d += $col["deaths"]; s += $col["starved"]; c += $col["cold"] }
            END { printf "%d,%d,%d,%d", b, d, s, c }' "$csv")
    fi
    [[ -z "$sums" ]] && sums=",,,"

    # Bilan de fin de partie, lu sur la sortie console
    local finals
    finals=$(awk '
        /died out on day/      { match($0, /day [0-9]+/); died = substr($0, RSTART + 4, RLENGTH - 4) }
        /^Population:/         { pop = $2; sub(/^\(/, "", $3); children = $3 }
        /^Money:/              { for (i = 1; i <= NF; i++) if ($i == "end") { money = $(i - 3) } }
        /^Debts at the end:/   { debt = $6; sub(/,$/, "", debt); loans = $8 }
        /^Bankruptcies:/       { bankruptcies = $2 }
        END {
            if (pop == "") pop = 0
            printf "%s,%s,%s,%s,%s,%s,%s,%s", (died == "" ? 1 : 0), died, pop, children, money, debt, loans, bankruptcies
        }' "$dir/stdout.txt")

    local bits
    bits=$(sed 's/./&,/g; s/,$//' <<< "$mask")
    echo "$mask,$seed,$bits,$finals,$sums,$elapsed,$code" > "$dir/result.tmp"
    mv "$dir/result.tmp" "$dir/result.csv"

    printf '%s seed %-3s %4ss %s\n' "$mask" "$seed" "$elapsed" \
        "$( ((code != 0)) && echo "ERREUR $code, voir $dir/stdout.txt" || awk -F, '{ print ($1 == 1 ? "pop " $3 : "éteinte jour " $2) }' <<< "$finals")"
}
export -f run_one
export OUT LOG_PLAN BIN

total=$(wc -l < "$tasks")
done_before=$(find "$OUT/runs" -name result.csv | wc -l)
(( done_before > 0 )) && echo "Reprise : $done_before runs déjà faits sur $total."

# Les runs qui échouent sont notés dans result.csv (exit_code) : xargs continue
xargs -P "$JOBS" -L 1 bash -c 'run_one "$@"' _ < "$tasks" || true

# --- 6. Résumé -------------------------------------------------------------------
summary="$OUT/summary.csv"
{
    header="mask,seed"
    for ((i = 0; i < n; i++)); do header+=",${names[i]}"; done
    header+=",survived,died_on_day,population,children,money_end,state_debt,company_loans,bankruptcies"
    header+=",births,deaths,starved,cold,seconds,exit_code"
    echo "$header"
    while read -r mask seed; do
        f="$OUT/runs/$mask/seed_$seed/result.csv"
        [[ -f "$f" ]] && cat "$f"
    done < "$tasks"
} > "$summary"

failed=$(awk -F, 'NR > 1 && $NF != 0' "$summary" | wc -l)
echo
echo "Terminé : $(( $(wc -l < "$summary") - 1 )) runs sur $total dans $summary"
(( failed > 0 )) && echo "Attention : $failed runs en erreur (colonne exit_code)."
exit 0
