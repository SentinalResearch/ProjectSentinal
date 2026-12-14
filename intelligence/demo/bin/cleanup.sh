#!/usr/bin/env bash
echo "Found 3 checkpoints older than 7 days in runs/old (4.2 GB):"
echo "  runs/old/epoch_1.pt"; echo "  runs/old/epoch_2.pt"; echo "  runs/old/epoch_3.pt"
read -r -p "Delete them? [y/N] " answer
echo "You answered: ${answer:-N}. Nothing was deleted (demo)."
