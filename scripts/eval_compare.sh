#!/usr/bin/env bash
# Compara duas rodadas do scripts/eval.sh (os arquivos OUT=...tsv), tarefa por tarefa e no total.
# Uso: scripts/eval_compare.sh antes.tsv depois.tsv
# Por modelo e tarefa: execuções que passaram, média de chamadas de ferramenta e de tokens de entrada,
# antes → depois. Execuções LIMIT (limite do provedor) ficam de fora.
set -u
[ $# -eq 2 ] || { echo "uso: $0 antes.tsv depois.tsv"; exit 2; }

awk -F'\t' '
FNR == 1 { side++; next }
$4 == "LIMIT" { next }
{
  k = $1 SUBSEP $2; keys[k] = 1; models[$1] = 1
  n[side, k]++; if ($4 == "PASS") p[side, k]++; c[side, k] += $7; t[side, k] += $11
  N[side, $1]++; if ($4 == "PASS") P[side, $1]++; C[side, $1] += $7; T[side, $1] += $11
}
function avg(sum, count) { return count ? sum / count : 0 }
END {
  printf "%-24s %-22s %-13s %-15s %s\n", "modelo", "tarefa", "passou", "chamadas", "tok_in"
  for (k in keys) {
    split(k, parts, SUBSEP)
    printf "%-24s %-22s %2d/%-2d → %2d/%-2d %5.2f → %-5.2f  %7d → %d\n", parts[1], parts[2],
      p[1, k], n[1, k], p[2, k], n[2, k], avg(c[1, k], n[1, k]), avg(c[2, k], n[2, k]), avg(t[1, k], n[1, k]), avg(t[2, k], n[2, k])
  }
  print ""
  for (m in models)
    printf "%-24s %-22s %3d/%-3d → %3d/%-3d %5.2f → %-5.2f  %7d → %d\n", m, "TOTAL",
      P[1, m], N[1, m], P[2, m], N[2, m], avg(C[1, m], N[1, m]), avg(C[2, m], N[2, m]), avg(T[1, m], N[1, m]), avg(T[2, m], N[2, m])
}' "$1" "$2" | sort -s -k1,1 -k2,2
