"""Gauntlet Loop Autônomo 100% local via Basalt (`qwen4`).

Varre continuamente uma lista explícita de módulos 100% safe Rust (excluindo drivers
de hardware e qualquer arquivo com `unsafe`). Em cada janela:
  1. Scout (`qwen4`, contexto limpo) busca APENAS bugs reais, panics/crashes,
     edge cases de validação, falhas reais de UX ou lacunas objetivas de teste.
  2. Se encontrar algo real (`found: true`), dispara `gauntlet_local.run_task`
     (Builder + Portão fmt/clippy/test + Crítico independente + commit atômico + push).
  3. Atualiza relatório e nota do Segundo Cérebro em tempo real.
  4. Para automaticamente quando uma varredura inteira não aprovar mais melhorias
     OU quando o arquivo sentinela `--stop-file` existir.
"""

from __future__ import annotations

import argparse
import re
import sys
from datetime import datetime
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import gauntlet_local as gl  # noqa: E402

SAFE_MODULES = (
    "crates/core/src/color.rs",
    "crates/core/src/config.rs",
    "crates/core/src/effects.rs",
    "crates/core/src/ipc.rs",
    "crates/core/src/layout.rs",
    "crates/core/src/lcd_scene.rs",
    "crates/core/src/strimer.rs",
    "crates/engine/src/logger.rs",
    "crates/engine/src/main.rs",
    "crates/import/src/api.rs",
    "crates/import/src/lib.rs",
    "crates/sensors/src/lib.rs",
    "crates/sensors/src/media.rs",
    "crates/sensors/src/system.rs",
    "crates/ui/src/icons.rs",
    "crates/ui/src/ipc_client.rs",
    "crates/ui/src/preview.rs",
    "crates/ui/src/tabs_home.rs",
    "crates/ui/src/tabs_lcd.rs",
    "crates/ui/src/tabs_lighting.rs",
    "crates/ui/src/theme.rs",
    "crates/cli/src/main.rs",
)

SCOUT_SYS = (
    "Você é o SCOUT rigoroso e pragmático (YAGNI) de um projeto Rust em produção (RGB CtrlDeck).\n"
    "Analise o trecho de código e procure SOMENTE problemas REAIS de alto valor:\n"
    "- bug lógico, panic possível (unwrap/indexação/divisão por zero/overflow),\n"
    "- falta de validação de entrada/borda (NaN, Inf, tamanho excessivo, string vazia),\n"
    "- falha real de segurança ou de UX em PT-BR,\n"
    "- lacuna objetiva de teste em lógica pura crítica.\n"
    "PROIBIDO sugerir: refactors cosméticos, renomeações, comentários, micro-otimizações sem prova, "
    "helpers artificiais, testes de widget egui ou uso de `unsafe`.\n"
    "Se o trecho estiver sólido, responda {\"found\": false}.\n"
    "Responda EXCLUSIVAMENTE com JSON válido:\n"
    '{"found": true/false, "id": "slug-curto", "aspect": "Categoria", '
    '"task": "descrição cirúrgica e pequena do fix (máx 4 linhas) + teste se for lógica pura", '
    '"rubric": "2-3 critérios objetivos de aceite"}'
)


def make_windows(total_lines: int, size: int = 300, overlap: int = 20) -> list[tuple[int, int]]:
    if total_lines <= size:
        return [(1, total_lines)]
    out: list[tuple[int, int]] = []
    start = 1
    while start <= total_lines:
        end = min(total_lines, start + size - 1)
        out.append((start, end))
        if end == total_lines:
            break
        start = end - overlap + 1
    return out


def slugify(raw: str) -> str:
    s = re.sub(r"[^a-z0-9-]+", "-", raw.lower()).strip("-")
    return (s[:32] or "auto-fix").strip("-")


def update_obsidian_auto(
    note_path: Path,
    branch: str,
    model: str,
    pass_num: int,
    state_label: str,
    results: list[dict],
) -> None:
    note_path.parent.mkdir(parents=True, exist_ok=True)
    ts = datetime.now().strftime("%Y-%m-%d %H:%M")
    ok_count = sum(1 for r in results if r["status"] == "APROVADO")
    total_tok = sum(r.get("total_tokens", 0) for r in results)
    lines = [
        "---",
        "title: RGB CtrlDeck - Gauntlet Autonomo v1.2",
        f"date: {datetime.now().strftime('%Y-%m-%d')}",
        "status: ativo" if state_label == "RODANDO" else "concluido",
        "tags:",
        "  - projeto",
        "  - gauntlet",
        "  - qwen4",
        "  - autonomo",
        "---",
        "",
        "# RGB CtrlDeck — Gauntlet Autônomo `v1.2` (100% Local)",
        "",
        f"> **Estado:** `{state_label}` | **Atualizado:** {ts} | **Modelo:** `{model}` | **Branch:** `{branch}` | **Varredura:** #{pass_num}",
        f"> **Aprovadas:** **{ok_count}/{len(results)}** tentadas | **Tokens locais:** `{total_tok:,}` (0 tokens de nuvem)",
        "",
        "## Melhorias Processadas",
        "",
        "| ID | Aspecto | Arquivo | Status | Rodadas | Commit | Rollback |",
        "|---|---|---|---|---:|---|---|",
    ]
    for r in results:
        sha = f"`{r['sha']}`" if r.get("sha") else "—"
        rb = f"`git revert {r['sha']}`" if r.get("sha") else "*(restaurado)*"
        lines.append(
            f"| `{r['id']}` | {r['aspect']} | `{r['file']}` | **{r['status']}** | {r['rounds']} | {sha} | {rb} |"
        )
    lines += [
        "",
        "## Como parar",
        "- Crie o arquivo sentinela `STOP_GAUNTLET` na pasta de scratch ou peça ao agente para parar.",
        "- Rollback geral para `v1.1.0`: `git checkout main` (tag `v1.1.0`).",
        "",
        "## Links",
        "- [[RGB CtrlDeck]]",
        "- [[RGB CtrlDeck - Gauntlet Loop]]",
        "- [[Home]]",
        "",
    ]
    note_path.write_text("\n".join(lines), encoding="utf-8")


def main() -> int:
    parser = argparse.ArgumentParser(description="Gauntlet Autônomo 100% local (Scout+Builder+Critic).")
    parser.add_argument("--url", default="http://127.0.0.1:8080")
    parser.add_argument("--model", default="qwen4")
    parser.add_argument("--repo", default=".")
    parser.add_argument("--max-passes", type=int, default=3)
    parser.add_argument("--max-rounds", type=int, default=4)
    parser.add_argument("--max-commits", type=int, default=12)
    parser.add_argument("--reasoning-effort", default="low")
    parser.add_argument("--auto-commit", action="store_true")
    parser.add_argument("--push-remote", default=None)
    parser.add_argument("--report", default="gauntlet_auto_report.md")
    parser.add_argument("--obsidian-note", default=None)
    parser.add_argument("--stop-file", default=None)
    args = parser.parse_args()

    repo = Path(args.repo).resolve()
    rc, branch = gl.run_cmd(["git", "branch", "--show-current"], repo)
    branch = branch.strip()
    if rc != 0 or branch in ("main", "master", ""):
        print(f"BLOQUEADO: branch atual '{branch}'. Use uma branch gauntlet/*.", file=sys.stderr)
        return 2

    stop_path = Path(args.stop_file) if args.stop_file else None
    obs_path = Path(args.obsidian_note) if args.obsidian_note else None
    report_lines = [
        f"# Relatório Gauntlet Autônomo (`{args.model}`)",
        f"- **Início:** {datetime.now().isoformat(timespec='seconds')}",
        f"- **Branch:** `{branch}`",
        "",
    ]
    results: list[dict] = []
    seen_ids: set[str] = set()
    approved_total = 0
    stop_reason = "limite de varreduras atingido"

    for pnum in range(1, args.max_passes + 1):
        approved_this_pass = 0
        print(f"\n==================== VARREDURA #{pnum}/{args.max_passes} ====================", flush=True)
        for rel_file in SAFE_MODULES:
            if stop_path and stop_path.exists():
                stop_reason = "arquivo sentinela STOP_GAUNTLET detectado"
                break
            if approved_total >= args.max_commits:
                stop_reason = f"teto de {args.max_commits} melhorias aprovadas atingido"
                break
            if gl.is_blocked_path(rel_file):
                continue
            target = repo / rel_file
            if not target.is_file():
                continue

            total_lines = len(target.read_text(encoding="utf-8").splitlines())
            for s, e in make_windows(total_lines, size=300, overlap=20):
                if stop_path and stop_path.exists():
                    stop_reason = "arquivo sentinela STOP_GAUNTLET detectado"
                    break
                if approved_total >= args.max_commits:
                    stop_reason = f"teto de {args.max_commits} melhorias aprovadas atingido"
                    break

                snippet = gl.read_exact_slice(target, s, e)
                user_scout = (
                    f"## Arquivo: `{rel_file}` (linhas {s}..{e} de {total_lines})\n"
                    f"```rust\n{snippet}\n```\n"
                    "Avalie com rigor YAGNI. Retorne apenas o JSON."
                )
                print(f"[Scout] {rel_file}:{s}-{e}...", flush=True)
                try:
                    raw, usage = gl.call_basalt(
                        args.url, args.model, SCOUT_SYS, user_scout,
                        temperature=0.1, max_tokens=4096,
                        reasoning_effort=args.reasoning_effort,
                    )
                    obj = gl.extract_json_object(raw)
                except Exception as exc:
                    print(f"  [Scout ERRO] {exc}", flush=True)
                    continue

                if not obj.get("found"):
                    print(f"  [Scout] sólido (tok={usage.get('total_tokens', 0)})", flush=True)
                    continue

                tid = slugify(str(obj.get("id", "auto-fix")))
                if tid in seen_ids:
                    print(f"  [Scout] pulando id já visto: {tid}", flush=True)
                    continue
                seen_ids.add(tid)

                task_text = str(obj.get("task", "")).strip()
                if not task_text:
                    continue

                spec = {
                    "id": tid,
                    "aspect": str(obj.get("aspect", "Qualidade")),
                    "file": rel_file,
                    "start_line": s,
                    "end_line": e,
                    "extra_windows": [],
                    "task": task_text,
                    "rubric": str(obj.get("rubric", "")).strip(),
                }
                print(f"  [Scout ACHOU] `{tid}`: {task_text[:140]}", flush=True)
                res = gl.run_task(
                    repo=repo,
                    branch=branch,
                    url=args.url,
                    model=args.model,
                    reasoning_effort=args.reasoning_effort,
                    max_rounds=args.max_rounds,
                    auto_commit=args.auto_commit,
                    push_remote=args.push_remote,
                    task_spec=spec,
                    report_lines=report_lines,
                )
                res["total_tokens"] = res.get("total_tokens", 0) + int(usage.get("total_tokens", 0))
                results.append(res)
                if res["status"] == "APROVADO":
                    approved_total += 1
                    approved_this_pass += 1

                Path(args.report).write_text("\n".join(report_lines) + "\n", encoding="utf-8")
                if obs_path:
                    update_obsidian_auto(obs_path, branch, args.model, pnum, "RODANDO", results)

            if (stop_path and stop_path.exists()) or approved_total >= args.max_commits:
                break

        if (stop_path and stop_path.exists()) or approved_total >= args.max_commits:
            break
        if approved_this_pass == 0:
            stop_reason = f"varredura #{pnum} completa sem novas melhorias aprovadas (convergiu!)"
            break

    report_lines.append(f"\n## Encerramento\n- **Motivo:** {stop_reason}\n- **Aprovadas:** {approved_total}/{len(results)}")
    Path(args.report).write_text("\n".join(report_lines) + "\n", encoding="utf-8")
    if obs_path:
        update_obsidian_auto(obs_path, branch, args.model, pnum, f"CONCLUÍDO ({stop_reason})", results)

    print(f"\n=== GAUNTLET AUTÔNOMO ENCERRADO: {stop_reason} ({approved_total} aprovadas) ===", flush=True)
    return 0


if __name__ == "__main__":
    sys.exit(main())
