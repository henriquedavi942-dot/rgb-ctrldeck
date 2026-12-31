"""Gauntlet Loop 100% local via Basalt (0 tokens de nuvem).

Fluxo sequencial por tarefa (1 chamada por vez na RTX 5070):
  1. Builder (contexto A) propõe edições cirúrgicas em JSON estrito.
  2. Validação de segurança (bloqueia drivers de hardware, Cargo.toml/lock e `unsafe`).
  3. Aplicação transacional (rollback automático se qualquer trecho não casar).
  4. Portão determinístico (`cargo fmt`, `cargo clippy -- -D warnings`, `cargo test`).
     - Se o Portão passar, o estado atual vira `working_base` (preserva o progresso
       para o refinamento pedido pelo Crítico na rodada seguinte).
  5. Crítico independente (contexto B — histórico zerado) audita `git diff` contra a régua.
  6. Aprovado: commit atômico opcional (`--auto-commit`), push de rollback (`--push-remote`)
     e atualização automática do relatório e da nota do Segundo Cérebro (`--obsidian-note`).
  7. Reprovado após `--max-rounds`: restaura o arquivo exatamente ao backup original.
"""

from __future__ import annotations

import argparse
import json
import re
import subprocess
import sys
import urllib.error
import urllib.request
from datetime import datetime
from pathlib import Path

BLOCKED_PREFIXES = (
    "crates/devices/src/ene_dram.rs",
    "crates/devices/src/deeprgb_e8.rs",
    "crates/devices/src/jungle_leopard_lcd.rs",
    "crates/devices/src/colorful_mb.rs",
    "crates/ram-helper/",
    "crates/sensor-helper/",
    "crates/engine/src/local_api.rs",
    "Cargo.toml",
    "Cargo.lock",
)

UNSAFE_RE = re.compile(r"\bunsafe\b")
THINK_RE = re.compile(r"<think>.*?</think>", re.DOTALL)
FENCE_RE = re.compile(r"```(?:json)?\s*(.*?)```", re.DOTALL)

BUILDER_SYS = (
    "Você é o BUILDER de um Gauntlet Loop em Rust. "
    "Responda EXCLUSIVAMENTE com um objeto JSON válido (sem texto antes/depois):\n"
    '{"summary": "resumo curto", "edits": [{"search": "trecho EXATO atual sem números de linha", "replace": "novo trecho"}]}\n'
    "Regras: preserve indentação exata; nunca use `unsafe`; nunca invente APIs inexistentes; "
    "cada `search` deve aparecer exatamente 1 vez no arquivo."
)

BUILDER_CREATE_SYS = (
    "Você é o BUILDER de um Gauntlet Loop em Rust criando um NOVO módulo do zero. "
    "Responda EXCLUSIVAMENTE com um objeto JSON válido (sem texto antes/depois):\n"
    '{"summary": "resumo curto", "content": "código Rust completo e válido do novo arquivo"}\n'
    "Regras: mantenha o módulo conciso (~180-320 linhas, sem comentários ou helpers redundantes); "
    "nunca use `unsafe`; nunca invente dependências fora das listadas; "
    "use apenas std e crates já presentes no crate alvo; inclua testes unitários `#[cfg(test)] mod tests`."
)

CRITIC_SYS = (
    "Você é o CRÍTICO INDEPENDENTE de um Gauntlet Loop em Rust. "
    "Você NÃO escreveu o código. Avalie o `git diff` com rigor contra a tarefa e a régua.\n"
    "Respeite YAGNI: reprove APENAS bugs reais, falhas lógicas, lacunas objetivas da tarefa ou "
    "violações diretas da régua fornecida. NUNCA peça over-engineering ou testes artificiais fora da régua.\n"
    "Responda EXCLUSIVAMENTE com um objeto JSON válido:\n"
    '{"verdict": "APROVADO" ou "REPROVADO", "issues": ["arquivo:linha - problema objetivo e como corrigir"]}\n'
)

DEFAULT_RUBRIC = (
    "1. Atende integralmente a tarefa sem código morto ou over-engineering.\n"
    "2. Zero `unsafe`, zero `unwrap()` em caminhos de produção/IO.\n"
    "3. Limites explícitos validados antes de alocar/decodificar/salvar.\n"
    "4. Testes unitários claros e determinísticos cobrindo casos de erro e sucesso.\n"
    "5. Mensagens de erro em PT-BR e aderentes ao estilo do arquivo."
)


def is_blocked_path(rel_path: str) -> bool:
    norm = rel_path.replace("\\", "/").lstrip("./")
    return any(norm == p or norm.startswith(p) for p in BLOCKED_PREFIXES)


def strip_thinking(text: str) -> str:
    return THINK_RE.sub("", text).strip()


def extract_json_object(raw: str) -> dict:
    cleaned = strip_thinking(raw)
    candidates = [cleaned]
    for m in FENCE_RE.finditer(cleaned):
        candidates.insert(0, m.group(1).strip())
    for cand in candidates:
        try:
            obj = json.loads(cand)
            if isinstance(obj, dict):
                return obj
        except json.JSONDecodeError:
            pass
        start = cand.find("{")
        end = cand.rfind("}")
        if start != -1 and end > start:
            try:
                obj = json.loads(cand[start : end + 1])
                if isinstance(obj, dict):
                    return obj
            except json.JSONDecodeError:
                continue
    raise ValueError(f"Resposta não contém JSON válido:\n{cleaned[:800]}")


def call_basalt(
    base_url: str,
    model: str,
    system: str,
    user: str,
    temperature: float,
    max_tokens: int,
    reasoning_effort: str,
    timeout: int = 900,
) -> tuple[str, dict]:
    payload = {
        "model": model,
        "messages": [
            {"role": "system", "content": system},
            {"role": "user", "content": user},
        ],
        "temperature": temperature,
        "max_tokens": max_tokens,
        "reasoning_effort": reasoning_effort,
    }
    data = json.dumps(payload).encode("utf-8")
    req = urllib.request.Request(
        f"{base_url.rstrip('/')}/v1/chat/completions",
        data=data,
        headers={"Content-Type": "application/json"},
    )
    try:
        with urllib.request.urlopen(req, timeout=timeout) as resp:
            body = json.loads(resp.read().decode("utf-8"))
    except urllib.error.HTTPError as exc:
        detail = exc.read().decode("utf-8", errors="replace")[:500]
        raise RuntimeError(f"HTTP {exc.code} do Basalt: {detail}") from exc
    msg = body["choices"][0]["message"]["content"] or ""
    finish = body["choices"][0].get("finish_reason", "")
    usage = body.get("usage", {})
    if finish == "length":
        usage = {**usage, "truncated": True}
    return msg, usage


def run_cmd(cmd: list[str], cwd: Path, timeout: int = 300) -> tuple[int, str]:
    proc = subprocess.run(
        cmd,
        cwd=cwd,
        capture_output=True,
        text=True,
        encoding="utf-8",
        errors="replace",
        timeout=timeout,
    )
    out = (proc.stdout + "\n" + proc.stderr).strip()
    return proc.returncode, out


def count_unsafe_in_code(code: str) -> int:
    """Conta ocorrências de `unsafe` apenas fora de comentários Rust (`//` e `/* */`)."""
    out: list[str] = []
    i = 0
    n = len(code)
    block_depth = 0
    in_line_comment = False
    in_str = False
    raw_hashes: int | None = None

    while i < n:
        ch = code[i]
        nxt = code[i + 1] if i + 1 < n else ""

        if in_line_comment:
            if ch == "\n":
                in_line_comment = False
                out.append("\n")
            i += 1
            continue

        if block_depth > 0:
            if ch == "/" and nxt == "*":
                block_depth += 1
                i += 2
            elif ch == "*" and nxt == "/":
                block_depth -= 1
                i += 2
            else:
                if ch == "\n":
                    out.append("\n")
                i += 1
            continue

        if raw_hashes is not None:
            out.append(ch)
            if ch == '"' and code[i + 1 : i + 1 + raw_hashes] == "#" * raw_hashes:
                out.append("#" * raw_hashes)
                i += 1 + raw_hashes
                raw_hashes = None
            else:
                i += 1
            continue

        if in_str:
            out.append(ch)
            if ch == "\\" and i + 1 < n:
                out.append(nxt)
                i += 2
                continue
            if ch == '"':
                in_str = False
            i += 1
            continue

        if ch == "/" and nxt == "/":
            in_line_comment = True
            i += 2
            continue
        if ch == "/" and nxt == "*":
            block_depth = 1
            i += 2
            continue
        if ch == "r":
            j = i + 1
            while j < n and code[j] == "#":
                j += 1
            if j < n and code[j] == '"':
                raw_hashes = j - (i + 1)
                out.append(code[i : j + 1])
                i = j + 1
                continue
        if ch == '"':
            in_str = True
            out.append(ch)
            i += 1
            continue

        out.append(ch)
        i += 1

    return len(UNSAFE_RE.findall("".join(out)))


def apply_edits_transactional(target: Path, edits: list[dict]) -> tuple[bool, str]:
    if not edits:
        return False, "Nenhuma edição retornada pelo Builder."
    original = target.read_text(encoding="utf-8")
    updated = original
    for idx, edit in enumerate(edits, 1):
        search = edit.get("search")
        replace = edit.get("replace")
        if not isinstance(search, str) or not isinstance(replace, str) or not search:
            return False, f"Edição #{idx} inválida (search/replace devem ser strings não-vazias)."
        if count_unsafe_in_code(replace) > count_unsafe_in_code(search):
            return False, f"Edição #{idx} bloqueada: uso de `unsafe` é proibido no loop local."
        count = updated.count(search)
        if count == 0:
            return False, f"Edição #{idx}: trecho `search` não encontrado no arquivo."
        if count > 1:
            return False, f"Edição #{idx}: trecho `search` aparece {count}x (inclua mais contexto)."
        updated = updated.replace(search, replace, 1)
    if updated == original:
        return False, "Edições não produziram alteração no arquivo."
    target.write_text(updated, encoding="utf-8")
    return True, f"{len(edits)} edição(ões) aplicada(s)."


def extract_error_excerpt(out: str, limit: int = 80) -> str:
    lines = out.splitlines()
    markers = ("failures:", "panicked at", "FAILED", "assertion", "error[", "error:", "Diff in")
    hit_indices = [i for i, l in enumerate(lines) if any(m in l for m in markers)]
    if not hit_indices:
        return "\n".join(lines[-limit:])
    keep: set[int] = set()
    for idx in hit_indices:
        for j in range(max(0, idx - 2), min(len(lines), idx + 8)):
            keep.add(j)
    selected = [lines[i] for i in sorted(keep)]
    if len(selected) > limit:
        selected = selected[:limit]
    return "\n".join(selected)


def run_quality_gate(repo: Path, fmt_files: list[str] | None = None) -> tuple[bool, str]:
    if fmt_files:
        fmt_cmd = ["rustfmt", "--edition", "2024", *fmt_files]
    else:
        fmt_cmd = ["cargo", "fmt"]
    steps = [
        (fmt_cmd, "rustfmt" if fmt_files else "cargo fmt"),
        (["cargo", "clippy", "--workspace", "--all-targets", "--", "-D", "warnings"], "clippy"),
        (["cargo", "test", "--workspace", "--", "--quiet"], "cargo test"),
    ]
    logs: list[str] = []
    for cmd, label in steps:
        rc, out = run_cmd(cmd, repo, timeout=300)
        if rc != 0:
            excerpt = extract_error_excerpt(out, limit=80)
            return False, f"FALHOU em `{label}` (exit {rc}):\n{excerpt}"
        logs.append(f"`{label}`: OK")
    return True, " | ".join(logs)


def apply_export_mod(lib_path: Path, mod_name: str) -> tuple[bool, str, str]:
    """Adiciona `pub mod <mod_name>;` em `lib_path` se ainda não existir.

    Retorna `(ok, msg, original_content)`.
    """
    if not re.fullmatch(r"[a-z][a-z0-9_]*", mod_name):
        return False, f"Nome de módulo inválido: `{mod_name}`.", ""
    if not lib_path.is_file():
        return False, f"`lib.rs` não encontrado: {lib_path}", ""
    original = lib_path.read_text(encoding="utf-8")
    decl = f"pub mod {mod_name};"
    if decl in original:
        return True, f"`{decl}` já exportado.", original
    lines = original.splitlines(keepends=True)
    last_mod_idx = -1
    for idx, line in enumerate(lines):
        if line.lstrip().startswith("pub mod "):
            last_mod_idx = idx
    insert_line = f"{decl}\n"
    if last_mod_idx >= 0:
        if not lines[last_mod_idx].endswith("\n"):
            lines[last_mod_idx] += "\n"
        lines.insert(last_mod_idx + 1, insert_line)
    else:
        lines.append(("\n" if lines and not lines[-1].endswith("\n") else "") + insert_line)
    lib_path.write_text("".join(lines), encoding="utf-8")
    return True, f"Adicionado `{decl}` em `{lib_path.name}`.", original


def write_new_file_checked(target: Path, content: str) -> tuple[bool, str]:
    if not isinstance(content, str) or not content.strip():
        return False, "Campo `content` vazio ou inválido."
    if count_unsafe_in_code(content) > 0:
        return False, "Criação bloqueada: uso de `unsafe` é proibido no loop local."
    target.parent.mkdir(parents=True, exist_ok=True)
    target.write_text(content if content.endswith("\n") else content + "\n", encoding="utf-8")
    return True, f"Arquivo criado ({len(content.splitlines())} linhas)."


def load_context_doc(repo: Path, context_doc: str | None) -> str:
    if not context_doc:
        return ""
    p = (repo / context_doc).resolve()
    if not p.is_file() or repo not in p.parents:
        return ""
    text = p.read_text(encoding="utf-8")
    if len(text) > 12000:
        text = text[:12000] + "\n...[truncado]..."
    return f"## Referência do Projeto (`{context_doc}`)\n{text}\n\n"


def read_exact_slice(target: Path, start_line: int | None, end_line: int | None) -> str:
    lines = target.read_text(encoding="utf-8").splitlines()
    s = max(1, start_line or 1)
    e = min(len(lines), end_line or len(lines))
    return "\n".join(lines[s - 1 : e])


def write_obsidian_note(note_path: Path, branch: str, model: str, results: list[dict], push_remote: str | None) -> None:
    note_path.parent.mkdir(parents=True, exist_ok=True)
    ts = datetime.now().strftime("%Y-%m-%d %H:%M")
    ok_count = sum(1 for r in results if r["status"] == "APROVADO")
    total_tokens = sum(r.get("total_tokens", 0) for r in results)
    lines = [
        "---",
        "title: RGB CtrlDeck - Gauntlet Loop",
        f"date: {datetime.now().strftime('%Y-%m-%d')}",
        "status: ativo",
        "tags:",
        "  - projeto",
        "  - gauntlet",
        "  - qwen4",
        "  - basalt",
        "---",
        "",
        "# RGB CtrlDeck — Gauntlet Loop (100% Local)",
        "",
        f"> **Atualizado:** {ts} | **Modelo:** `{model}` (RTX 5070 12 GB + DDR5 + NVMe `ple-io=direct`) | **Branch:** `{branch}`",
        f"> **Progresso:** **{ok_count}/{len(results)}** tarefas aprovadas | **Tokens locais:** `{total_tokens:,}` (0 tokens de nuvem)",
        "",
        "## Resultados da Bateria",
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
        "## Backup de Rollback",
        f"- Remote: `{push_remote or 'nenhum'}`",
        "- Voltar tudo para a release anterior: `git checkout main` ou `git reset --hard <tag>`",
        "- Desfazer apenas uma melhoria: `git revert <SHA>`",
        "",
        "## Links",
        "- [[RGB CtrlDeck]]",
        "- [[Home]]",
        "",
    ]
    note_path.write_text("\n".join(lines), encoding="utf-8")


def run_task(
    *,
    repo: Path,
    branch: str,
    url: str,
    model: str,
    reasoning_effort: str,
    max_rounds: int,
    auto_commit: bool,
    push_remote: str | None,
    task_spec: dict,
    report_lines: list[str],
) -> dict:
    tid = task_spec["id"]
    aspect = task_spec.get("aspect", "Melhoria")
    rel_file = task_spec["file"].replace("\\", "/")
    task_text = task_spec["task"]
    rubric = (task_spec.get("rubric") or "").strip() or DEFAULT_RUBRIC
    create_file = bool(task_spec.get("create_file", False))
    export_mod = task_spec.get("export_mod")
    context_doc = task_spec.get("context_doc")
    context_block = load_context_doc(repo, context_doc)

    print(f"\n############################################################")
    print(f"TAREFA [{tid}] — {aspect} ({rel_file}){' [NOVO]' if create_file else ''}")
    print(f"############################################################")
    report_lines.append(f"\n# Tarefa `{tid}` — {aspect}")
    report_lines.append(f"- **Arquivo:** `{rel_file}`{' (novo módulo)' if create_file else ''}")

    if is_blocked_path(rel_file):
        msg = f"BLOQUEADO: `{rel_file}` está na lista de arquivos protegidos."
        print(msg, file=sys.stderr)
        report_lines.append(f"- **Status:** {msg}")
        return {"id": tid, "aspect": aspect, "file": rel_file, "status": "BLOQUEADO", "rounds": 0, "sha": "", "total_tokens": 0}

    lib_path: Path | None = None
    lib_backup: str | None = None
    mod_name: str | None = None
    if export_mod:
        rel_lib = str(export_mod["lib_file"]).replace("\\", "/")
        mod_name = str(export_mod["mod_name"]).strip()
        if is_blocked_path(rel_lib):
            msg = f"BLOQUEADO: `export_mod.lib_file` `{rel_lib}` está protegido."
            print(msg, file=sys.stderr)
            report_lines.append(f"- **Status:** {msg}")
            return {"id": tid, "aspect": aspect, "file": rel_file, "status": "BLOQUEADO", "rounds": 0, "sha": "", "total_tokens": 0}
        lib_cand = (repo / rel_lib).resolve()
        if not lib_cand.is_file() or repo not in lib_cand.parents:
            msg = f"`export_mod.lib_file` inválido: {lib_cand}"
            print(msg, file=sys.stderr)
            report_lines.append(f"- **Status:** {msg}")
            return {"id": tid, "aspect": aspect, "file": rel_file, "status": "ERRO", "rounds": 0, "sha": "", "total_tokens": 0}
        lib_path = lib_cand
        lib_backup = lib_path.read_text(encoding="utf-8")

    target = (repo / rel_file).resolve()
    if repo not in target.parents:
        msg = f"Arquivo fora do repositório: {target}"
        print(msg, file=sys.stderr)
        report_lines.append(f"- **Status:** {msg}")
        return {"id": tid, "aspect": aspect, "file": rel_file, "status": "ERRO", "rounds": 0, "sha": "", "total_tokens": 0}

    file_existed_originally = target.is_file()
    if create_file and file_existed_originally:
        msg = f"PULADO: `{rel_file}` já existe (modo create_file)."
        print(msg)
        report_lines.append(f"- **Status:** {msg}")
        return {"id": tid, "aspect": aspect, "file": rel_file, "status": "PULADO", "rounds": 0, "sha": "", "total_tokens": 0}
    if not create_file and not file_existed_originally:
        msg = f"Arquivo inválido: {target}"
        print(msg, file=sys.stderr)
        report_lines.append(f"- **Status:** {msg}")
        return {"id": tid, "aspect": aspect, "file": rel_file, "status": "ERRO", "rounds": 0, "sha": "", "total_tokens": 0}

    original_backup = target.read_text(encoding="utf-8") if file_existed_originally else ""
    working_base: str | None = original_backup if file_existed_originally else None
    base_has_passing_gate = False

    def restore_all() -> None:
        if file_existed_originally:
            target.write_text(original_backup, encoding="utf-8")
        elif target.exists():
            target.unlink()
        if lib_path is not None and lib_backup is not None:
            lib_path.write_text(lib_backup, encoding="utf-8")

    windows: list[tuple[int | None, int | None]] = []
    if task_spec.get("start_line") is not None or task_spec.get("end_line") is not None:
        windows.append((task_spec.get("start_line"), task_spec.get("end_line")))
    for extra in task_spec.get("extra_windows", []):
        if isinstance(extra, str):
            s_str, e_str = extra.split(":", 1)
            windows.append((int(s_str), int(e_str)))
        else:
            windows.append((extra[0], extra[1]))
    if not windows:
        windows.append((None, None))

    feedback = ""
    approved = False
    summary_final = tid
    total_tokens = 0
    rounds_used = 0

    for rnd in range(1, max_rounds + 1):
        rounds_used = rnd
        print(f"\n=== [{tid}] RODADA {rnd}/{max_rounds} ===")
        report_lines.append(f"\n## [{tid}] Rodada {rnd}")

        use_edit_mode = (not create_file) or (working_base is not None)

        if working_base is not None:
            target.write_text(working_base, encoding="utf-8")
            if lib_path is not None and mod_name is not None:
                ok_mod, mod_msg, _ = apply_export_mod(lib_path, mod_name)
                if not ok_mod:
                    restore_all()
                    return {"id": tid, "aspect": aspect, "file": rel_file, "status": "ERRO", "rounds": rnd, "sha": "", "total_tokens": total_tokens}
        else:
            if target.exists():
                target.unlink()
            if lib_path is not None and lib_backup is not None:
                lib_path.write_text(lib_backup, encoding="utf-8")

        if use_edit_mode:
            if base_has_passing_gate:
                if create_file:
                    cur_txt = working_base or ""
                    code_ctx = (
                        "### Conteúdo atual do novo módulo (JÁ PASSA em fmt/clippy/test — refine apenas os pontos do Crítico!)\n"
                        f"```rust\n{cur_txt}\n```"
                    )
                else:
                    _, cur_diff = run_cmd(["git", "diff", "--", rel_file], repo)
                    excerpts = []
                    for s, e in windows:
                        e_exp = (e + 60) if e is not None else None
                        label = f"Linhas {s or 1}..{e_exp or 'EOF'}"
                        excerpts.append(f"### {label}\n```rust\n{read_exact_slice(target, s, e_exp)}\n```")
                    code_ctx = (
                        "### `git diff` atual (JÁ PASSA em fmt/clippy/test — refine apenas os pontos do Crítico!)\n"
                        f"```diff\n{cur_diff}\n```\n\n"
                        "### Trechos exatos atuais do arquivo\n" + "\n\n".join(excerpts)
                    )
            else:
                excerpts = []
                for s, e in windows:
                    label = f"Linhas {s or 1}..{e or 'EOF'}"
                    excerpts.append(f"### {label}\n```rust\n{read_exact_slice(target, s, e)}\n```")
                code_ctx = "\n\n".join(excerpts)

            sys_prompt = BUILDER_SYS
            user_builder = (
                f"{context_block}"
                f"## Tarefa\n{task_text}\n\n"
                f"## Régua de Qualidade\n{rubric}\n\n"
                f"## Contexto atual de `{rel_file}`\n{code_ctx}\n"
            )
        else:
            sys_prompt = BUILDER_CREATE_SYS
            user_builder = (
                f"{context_block}"
                f"## Tarefa (CRIAR NOVO ARQUIVO `{rel_file}`)\n{task_text}\n\n"
                f"## Régua de Qualidade\n{rubric}\n"
            )
        if feedback:
            user_builder += f"\n## Feedback da rodada anterior (corrija TUDO)\n{feedback}\n"

        print(f"-> Chamando Builder local ({'edit' if use_edit_mode else 'create'})...")
        b_usage: dict = {}
        try:
            b_raw, b_usage = call_basalt(
                url, model, sys_prompt, user_builder,
                temperature=0.15, max_tokens=16384,
                reasoning_effort=reasoning_effort,
            )
            total_tokens += int(b_usage.get("total_tokens", 0))
            b_obj = extract_json_object(b_raw)
            summary = str(b_obj.get("summary", "")).strip()
            summary_final = summary or summary_final
            if use_edit_mode:
                edits = b_obj.get("edits", [])
                print(f"   Builder: {summary} ({len(edits)} edições, tok={b_usage.get('total_tokens', 0)})")
                report_lines.append(f"- **Builder:** {summary} ({len(edits)} edições, usage=`{b_usage}`)")
                ok_apply, apply_msg = apply_edits_transactional(target, edits)
            else:
                new_content = b_obj.get("content", "")
                ok_apply, apply_msg = write_new_file_checked(target, new_content)
                print(f"   Builder [create]: {summary} — {apply_msg} (tok={b_usage.get('total_tokens', 0)})")
                report_lines.append(f"- **Builder [create]:** {summary} — {apply_msg} (usage=`{b_usage}`)")
                if ok_apply and lib_path is not None and mod_name is not None:
                    ok_mod, mod_msg, _ = apply_export_mod(lib_path, mod_name)
                    if not ok_mod:
                        ok_apply, apply_msg = False, mod_msg
                    else:
                        print(f"   Export: {mod_msg}")
        except Exception as exc:
            feedback = f"Erro ao gerar/parsear JSON do Builder (usage={b_usage}): {exc}"
            print(f"   [FALHA] {feedback[:500]}")
            report_lines.append(f"- **Builder ERRO:** `{exc}` (usage=`{b_usage}`)")
            continue

        if not ok_apply:
            feedback = f"Falha ao aplicar: {apply_msg}"
            print(f"   [FALHA] {feedback}")
            report_lines.append(f"- **Apply ERRO:** `{apply_msg}`")
            continue

        print("-> Rodando portão determinístico (rustfmt / clippy / test)...")
        fmt_targets = [rel_file]
        if lib_path is not None:
            fmt_targets.append(str(lib_path.relative_to(repo)).replace("\\", "/"))
        ok_gate, gate_msg = run_quality_gate(repo, fmt_targets)
        if not ok_gate:
            feedback = gate_msg
            print(f"   [FALHA] {gate_msg[:400]}")
            report_lines.append(f"- **Portão:** FALHOU\n```\n{gate_msg[:1500]}\n```")
            if not base_has_passing_gate and target.exists():
                # Acumula correções parciais (tanto em create quanto em edit) para não oscilar
                # voltando sempre ao estado da rodada 1. Se todas as rodadas falharem,
                # `restore_all()` restaura o estado original ao final.
                working_base = target.read_text(encoding="utf-8")
            continue
        print(f"   Portão OK: {gate_msg}")
        report_lines.append(f"- **Portão:** {gate_msg}")

        # Preserva este estado como nova base (já compila e passa em todos os testes!).
        working_base = target.read_text(encoding="utf-8")
        base_has_passing_gate = True

        if create_file:
            diff_txt = f"=== NOVO ARQUIVO: {rel_file} ===\n" + working_base
            if lib_path is not None:
                _, lib_diff = run_cmd(["git", "diff", "--", str(lib_path.relative_to(repo)).replace("\\", "/")], repo)
                if lib_diff.strip():
                    diff_txt += f"\n\n=== EXPORT ===\n{lib_diff}"
        else:
            _, diff_txt = run_cmd(["git", "diff", "--", rel_file], repo)

        user_critic = (
            f"{context_block}"
            f"## Tarefa\n{task_text}\n\n"
            f"## Régua de Qualidade\n{rubric}\n\n"
            f"## Resultado do Portão Automático\n{gate_msg}\n\n"
            f"## `git diff` completo\n```diff\n{diff_txt}\n```\n"
        )
        print("-> Chamando Crítico independente (contexto zerado)...")
        c_usage: dict = {}
        try:
            c_raw, c_usage = call_basalt(
                url, model, CRITIC_SYS, user_critic,
                temperature=0.1, max_tokens=8192,
                reasoning_effort=reasoning_effort,
            )
            total_tokens += int(c_usage.get("total_tokens", 0))
            c_obj = extract_json_object(c_raw)
            verdict = str(c_obj.get("verdict", "")).upper().strip()
            issues = c_obj.get("issues", [])
            print(f"   Crítico: {verdict} (issues={len(issues)}, tok={c_usage.get('total_tokens', 0)})")
            report_lines.append(f"- **Crítico:** `{verdict}` (usage=`{c_usage}`)")
            for iss in issues:
                print(f"     - {iss}")
                report_lines.append(f"  - {iss}")
        except Exception as exc:
            feedback = f"Erro ao gerar/parsear JSON do Crítico (usage={c_usage}): {exc}"
            print(f"   [FALHA] {feedback[:500]}")
            report_lines.append(f"- **Crítico ERRO:** `{exc}` (usage=`{c_usage}`)")
            continue

        if verdict == "APROVADO":
            approved = True
            break
        feedback = "Crítico REPROVOU o diff atual com os seguintes pontos (edite o diff atual para corrigir todos):\n" + "\n".join(f"- {i}" for i in issues)

    sha = ""
    if approved:
        report_lines.append(f"\n- **Resultado `{tid}`:** **APROVADO**")
        if auto_commit:
            short_msg = re.sub(r"\s+", " ", summary_final)[:68]
            add_paths = [rel_file]
            if lib_path is not None:
                add_paths.append(str(lib_path.relative_to(repo)).replace("\\", "/"))
            run_cmd(["git", "add", "--", *add_paths], repo)
            rc, c_out = run_cmd(["git", "commit", "-m", f"gauntlet({tid}): {short_msg}"], repo)
            if rc == 0:
                _, sha_raw = run_cmd(["git", "rev-parse", "--short", "HEAD"], repo)
                sha = sha_raw.strip()
                print(f"-> Commit atômico criado: {sha} (`gauntlet({tid})`)")
                report_lines.append(f"- **Commit:** `{sha}` (rollback: `git revert {sha}`)")
                if push_remote:
                    prc, pout = run_cmd(["git", "push", push_remote, branch], repo, timeout=60)
                    if prc == 0:
                        print(f"-> Push backup OK: {push_remote}/{branch}")
                    else:
                        print(f"-> [AVISO] Push backup falhou: {pout[:200]}")
            else:
                print(f"-> [AVISO] Commit falhou: {c_out[:200]}")
    else:
        restore_all()
        report_lines.append(
            f"\n- **Resultado `{tid}`:** **REPROVADO** após {max_rounds} rodadas — estado restaurado ao original."
        )

    return {
        "id": tid,
        "aspect": aspect,
        "file": rel_file,
        "status": "APROVADO" if approved else "REPROVADO",
        "rounds": rounds_used,
        "sha": sha,
        "total_tokens": total_tokens,
    }


def main() -> int:
    parser = argparse.ArgumentParser(description="Gauntlet Loop 100% local via Basalt.")
    parser.add_argument("--url", default="http://127.0.0.1:8080")
    parser.add_argument("--model", default="qwen4")
    parser.add_argument("--repo", default=".")
    parser.add_argument("--queue", default=None, help="Arquivo JSON com lista de tarefas")
    parser.add_argument("--file", default=None, help="Caminho relativo ao repositório (modo único)")
    parser.add_argument("--id", default="task-1")
    parser.add_argument("--aspect", default="Melhoria")
    parser.add_argument("--start-line", type=int, default=None)
    parser.add_argument("--end-line", type=int, default=None)
    parser.add_argument("--extra-window", action="append", default=[], help="Formato start:end")
    parser.add_argument("--task", default="")
    parser.add_argument("--rubric", default="")
    parser.add_argument("--max-rounds", type=int, default=6)
    parser.add_argument("--reasoning-effort", default="low")
    parser.add_argument("--auto-commit", action="store_true")
    parser.add_argument("--push-remote", default=None)
    parser.add_argument("--report", default="gauntlet_report.md")
    parser.add_argument("--obsidian-note", default=None)
    args = parser.parse_args()

    repo = Path(args.repo).resolve()
    rc, branch = run_cmd(["git", "branch", "--show-current"], repo)
    branch = branch.strip()
    if rc != 0 or branch in ("main", "master", ""):
        print(f"BLOQUEADO: branch atual '{branch}'. Crie uma branch gauntlet/* primeiro.", file=sys.stderr)
        return 2

    if args.queue:
        tasks = json.loads(Path(args.queue).read_text(encoding="utf-8"))
    elif args.file and args.task:
        tasks = [{
            "id": args.id,
            "aspect": args.aspect,
            "file": args.file,
            "start_line": args.start_line,
            "end_line": args.end_line,
            "extra_windows": args.extra_window,
            "task": args.task,
            "rubric": args.rubric,
        }]
    else:
        parser.error("Informe --queue <arquivo.json> ou (--file + --task).")

    report_lines = [
        f"# Relatório Gauntlet Loop (`{args.model}`)",
        f"- **Data:** {datetime.now().isoformat(timespec='seconds')}",
        f"- **Branch:** `{branch}`",
        f"- **Tarefas na fila:** {len(tasks)}",
        "",
    ]
    results: list[dict] = []

    for spec in tasks:
        res = run_task(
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
        results.append(res)
        Path(args.report).write_text("\n".join(report_lines) + "\n", encoding="utf-8")
        if args.obsidian_note:
            write_obsidian_note(Path(args.obsidian_note), branch, args.model, results, args.push_remote)

    ok_count = sum(1 for r in results if r["status"] == "APROVADO")
    print(f"\n=== RESUMO FINAL: {ok_count}/{len(results)} tarefas APROVADAS ===")
    print(f"Relatório salvo em: {args.report}")
    return 0 if ok_count == len(results) else 1


if __name__ == "__main__":
    sys.exit(main())
