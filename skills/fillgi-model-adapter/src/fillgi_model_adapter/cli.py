"""JSON command line entry point for the Fillgi model adapter."""

import argparse
import json
import sys
from pathlib import Path

from huggingface_hub.utils import disable_progress_bars

from .hub import AdapterError, inspect, plan
from .pipeline import DEFAULT_BUDGET, convert, install, validate


def positive_int(value):
    number = int(value)
    if number <= 0:
        raise argparse.ArgumentTypeError("must be positive")
    return number


def parser_for_cli():
    parser = argparse.ArgumentParser(prog="fillgi-adapt", description=__doc__)
    sub = parser.add_subparsers(dest="command", required=True)
    for command in ("inspect", "plan", "convert", "validate", "install", "adapt"):
        p = sub.add_parser(command)
        if command in ("validate", "install"):
            p.add_argument("package", type=Path)
        else:
            p.add_argument("source", help="Hugging Face model URL or namespace/model")
            p.add_argument("--revision", help="Hub branch, tag or commit")
        if command in ("convert", "adapt"):
            p.add_argument("--output", type=Path, required=True)
            p.add_argument("--max-download-mib", type=positive_int, default=DEFAULT_BUDGET // 1024**2)
            p.add_argument("--strategy", choices=("reuse-onnx", "export-safetensors"))
        if command in ("convert", "validate", "install", "adapt"):
            required = command in ("install", "adapt")
            p.add_argument("--sample", type=Path, required=required, help="Spoken WAV validation input")
            p.add_argument("--expected", required=required, help="Expected phrase from the WAV")
            p.add_argument("--lang", help="Language code, e.g. ko")
            p.add_argument("--engine", type=Path, help="Path to the Fillgi transcribe example binary")
            p.add_argument("--progress", action="store_true", help="Emit JSON progress events to stderr")
        if command in ("install", "adapt"):
            p.add_argument("--models-dir", type=Path, help="Override the Fillgi app's model directory")
    return parser


def write_json(stream, data):
    # ASCII JSON is portable across Windows console code pages and subprocess pipes.
    print(json.dumps(data), file=stream, flush=True)


def execute(args):
    if args.command == "inspect":
        return inspect(args.source, args.revision)
    if args.command == "plan":
        return plan(inspect(args.source, args.revision))
    if (args.sample is None) != (args.expected is None):
        raise AdapterError("VALIDATION_ARGUMENTS", "Provide both --sample and --expected.")

    def progress(event):
        if args.progress:
            write_json(sys.stderr, event)

    options = dict(sample=args.sample, expected=args.expected, language=args.lang, engine=args.engine, progress=progress)
    if args.command == "validate":
        return validate(args.package, **options)
    if args.command == "install":
        return install(args.package, root=args.models_dir, **options)
    prepared = convert(args.source, args.output, revision=args.revision, strategy=args.strategy,
                       budget=args.max_download_mib * 1024**2, **options)
    if args.command == "adapt":
        return {**prepared, "installation": install(args.output, root=args.models_dir, **options)}
    return prepared


def main():
    args = parser_for_cli().parse_args()
    disable_progress_bars()
    try:
        result = execute(args)
    except KeyboardInterrupt:
        write_json(sys.stdout, {"ok": False, "error": {"code": "CANCELLED", "message": "Operation cancelled."}})
        return 130
    except AdapterError as error:
        write_json(sys.stdout, {"ok": False, "error": {"code": error.code, "message": str(error), **error.details}})
        return 1
    except OSError as error:
        write_json(sys.stdout, {"ok": False, "error": {"code": "IO_ERROR", "message": str(error)}})
        return 1
    except Exception as error:
        write_json(sys.stdout, {"ok": False, "error": {"code": "ADAPTER_FAILED", "message": str(error)}})
        return 1
    write_json(sys.stdout, {"ok": True, "result": result})
    return 0


if __name__ == "__main__":
    sys.exit(main())
