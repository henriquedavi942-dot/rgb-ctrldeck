"""Gauntlet Hub Loop Autônomo 100% local via Basalt (`qwen4`).

Duas fases sequenciais (0 tokens de nuvem):
  - Fase A (Roadmap): executa fila ordenada de tarefas do Hub Universal
    (`docs/UNIVERSAL_HUB_ROADMAP.md`) — Básico → Intermediário → Avançado.
    Cada módulo é validado por `cargo fmt`, `cargo clippy -- -D warnings`,
    `cargo test` e Crítico independente com rollback transacional.
  - Fase B (Refino contínuo): executa varredura Scout+Builder+Critic sobre
    os módulos safe existentes E os novos módulos `hub-*` até convergir
    ou até detectar `--stop-file`.

Ao encerrar, o modelo em nuvem e os revisores (`revisor-codigo`,
`revisor-design`, `guardiao`) auditam todos os commits da branch.
"""

from __future__ import annotations

import argparse
import json
import sys
from datetime import datetime
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import gauntlet_autonomous as ga  # noqa: E402
import gauntlet_local as gl  # noqa: E402

NEW_HUB_MODULES = (
    "crates/core/src/device_hub.rs",
    "crates/core/src/device_registry.rs",
    "crates/core/src/component_library.rs",
    "crates/core/src/layer_stack.rs",
    "crates/core/src/effects_library.rs",
    "crates/core/src/preset_catalog.rs",
    "crates/core/src/network_devices.rs",
    "crates/core/src/profile_bundle.rs",
    "crates/devices/src/wled_udp.rs",
    "crates/devices/src/openrgb_protocol.rs",
    "crates/devices/src/artnet_dmx.rs",
)


def update_obsidian_hub(
    note_path: Path,
    branch: str,
    model: str,
    phase_label: str,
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
        "  - hub-universal",
        "  - autonomo",
        "---",
        "",
        "# RGB CtrlDeck — Hub Universal Autônomo `v1.2` (100% Local)",
        "",
        f"> **Estado:** `{state_label}` | **Fase:** `{phase_label}` | **Atualizado:** {ts}",
        f"> **Modelo:** `{model}` | **Branch:** `{branch}` | **Aprovadas:** **{ok_count}/{len(results)}** | **Tokens locais:** `{total_tok:,}` (0 nuvem)",
        "",
        "## Histórico (Roadmap → Refino Contínuo)",
        "",
        "| Fase | ID | Aspecto | Arquivo | Status | Rodadas | Commit | Rollback |",
        "|---|---|---|---|---|---:|---|---|",
    ]
    for r in results:
        sha = f"`{r['sha']}`" if r.get("sha") else "—"
        rb = f"`git revert {r['sha']}`" if r.get("sha") else "*(restaurado/pulado)*"
        phase = r.get("phase", "A")
        lines.append(
            f"| {phase} | `{r['id']}` | {r['aspect']} | `{r['file']}` | **{r['status']}** | {r['rounds']} | {sha} | {rb} |"
        )
    lines += [
        "",
        "## Como parar e julgar",
        "- Diga **\"para o loop\"** no chat (ou crie `STOP_GAUNTLET` no scratch).",
        "- Ao parar, o modelo em nuvem + revisores (`revisor-codigo`, `revisor-design`, `guardiao`) auditam toda a branch antes do merge em `main`.",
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
    parser = argparse.ArgumentParser(description="Gauntlet Hub Loop (Fase A roadmap + Fase B refino contínuo).")
    parser.add_argument("--url", default="http://127.0.0.1:8080")
    parser.add_argument("--model", default="qwen4")
    parser.add_argument("--repo", default=".")
    parser.add_argument("--roadmap-queue", required=True)
    parser.add_argument("--context-doc", default="docs/UNIVERSAL_HUB_ROADMAP.md")
    parser.add_argument("--max-rounds", type=int, default=4)
    parser.add_argument("--max-scout-passes", type=int, default=2)
    parser.add_argument("--max-scout-commits", type=int, default=12)
    parser.add_argument("--reasoning-effort", default="low")
    parser.add_argument("--auto-commit", action="store_true")
    parser.add_argument("--push-remote", default=None)
    parser.add_argument("--report", default="gauntlet_hub_report.md")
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
    report_path = Path(args.report)
    queue = json.loads(Path(args.roadmap_queue).read_text(encoding="utf-8"))

    report_lines = [
        f"# Relatório Gauntlet Hub Loop (`{args.model}`)",
        f"- **Início:** {datetime.now().isoformat(timespec='seconds')}",
        f"- **Branch:** `{branch}`",
        f"- **Roadmap:** {len(queue)} tarefas",
        f"- **Contexto:** `{args.context_doc}`",
        "",
    ]
    results: list[dict] = []
    seen_ids: set[str] = set()
    stop_reason = "convergência atingida"

    # ---------------- FASE A: ROADMAP ----------------
    print("\n==================== FASE A: ROADMAP HUB UNIVERSAL ====================", flush=True)
    for spec in queue:
        if stop_path and stop_path.exists():
            stop_reason = "STOP_GAUNTLET detectado durante Fase A"
            break
        spec_with_ctx = {**spec, "context_doc": spec.get("context_doc") or args.context_doc}
        seen_ids.add(spec["id"])
        res = gl.run_task(
            repo=repo,
            branch=branch,
            url=args.url,
            model=args.model,
            reasoning_effort=args.reasoning_effort,
            max_rounds=args.max_rounds,
            auto_commit=args.auto_commit,
            push_remote=args.push_remote,
            task_spec=spec_with_ctx,
            report_lines=report_lines,
        )
        res["phase"] = "A"
        results.append(res)
        report_path.write_text("\n".join(report_lines) + "\n", encoding="utf-8")
        if obs_path:
            update_obsidian_hub(obs_path, branch, args.model, "Fase A (Roadmap)", "RODANDO", results)

    # ---------------- FASE B: REFINO CONTÍNUO (SCOUT) ----------------
    scout_modules = tuple(dict.fromkeys((*NEW_HUB_MODULES, *ga.SAFE_MODULES)))
    scout_approved = 0
    if not (stop_path and stop_path.exists()):
        print("\n==================== FASE B: REFINO CONTÍNUO (SCOUT) ====================", flush=True)
        for pnum in range(1, args.max_scout_passes + 1):
            approved_this_pass = 0
            print(f"\n--- Fase B / Varredura #{pnum}/{args.max_scout_passes} ---", flush=True)
            for rel_file in scout_modules:
                if stop_path and stop_path.exists():
                    stop_reason = "STOP_GAUNTLET detectado durante Fase B"
                    break
                if scout_approved >= args.max_scout_commits:
                    stop_reason = f"teto de {args.max_scout_commits} melhorias na Fase B atingido"
                    break
                if gl.is_blocked_path(rel_file):
                    continue
                target = repo / rel_file
                if not target.is_file():
                    continue
                total_lines = len(target.read_text(encoding="utf-8").splitlines())
                for s, e in ga.make_windows(total_lines, size=300, overlap=20):
                    if stop_path and stop_path.exists():
                        stop_reason = "STOP_GAUNTLET detectado durante Fase B"
                        break
                    if scout_approved >= args.max_scout_commits:
                        stop_reason = f"teto de {args.max_scout_commits} melhorias na Fase B atingido"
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
                            args.url, args.model, ga.SCOUT_SYS, user_scout,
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
                    tid = ga.slugify(str(obj.get("id", "auto-fix")))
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
                        "context_doc": args.context_doc,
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
                    res["phase"] = f"B{pnum}"
                    res["total_tokens"] = res.get("total_tokens", 0) + int(usage.get("total_tokens", 0))
                    results.append(res)
                    if res["status"] == "APROVADO":
                        scout_approved += 1
                        approved_this_pass += 1
                    report_path.write_text("\n".join(report_lines) + "\n", encoding="utf-8")
                    if obs_path:
                        update_obsidian_hub(obs_path, branch, args.model, f"Fase B (Varredura #{pnum})", "RODANDO", results)
                if (stop_path and stop_path.exists()) or scout_approved >= args.max_scout_commits:
                    break
            if (stop_path and stop_path.exists()) or scout_approved >= args.max_scout_commits:
                break
            if approved_this_pass == 0:
                stop_reason = f"varredura Fase B #{pnum} sem novas melhorias aprovadas (convergiu!)"
                break

    ok_total = sum(1 for r in results if r["status"] == "APROVADO")
    report_lines.append(f"\n## Encerramento\n- **Motivo:** {stop_reason}\n- **Aprovadas:** {ok_total}/{len(results)}")
    report_path.write_text("\n".join(report_lines) + "\n", encoding="utf-8")
    if obs_path:
        update_obsidian_hub(obs_path, branch, args.model, "Finalizado", f"CONCLUÍDO ({stop_reason})", results)

    print(f"\n=== GAUNTLET HUB LOOP ENCERRADO: {stop_reason} ({ok_total}/{len(results)} aprovadas) ===", flush=True)
    return 0


if __name__ == "__main__":
    sys.exit(main())
