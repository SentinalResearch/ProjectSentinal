import time, sys, random
random.seed(1)
total, loss = 40, 2.31
print("Loading dataset: 12,000 examples, 40 steps per epoch", flush=True)
for epoch in range(1, 4):
    for step in range(1, total + 1):
        loss = max(0.08, loss * 0.985 + random.uniform(-0.01, 0.01))
        bar = "#" * (step * 20 // total)
        sys.stdout.write(f"\rEpoch {epoch}/3 [{bar:<20}] {step}/{total} loss={loss:.4f} lr=0.0003")
        sys.stdout.flush()
        time.sleep(1.5)
    print(f"\nEpoch {epoch}/3 done: val_loss={loss*1.08:.4f}", flush=True)
    print(f"Saved checkpoint to runs/demo/epoch_{epoch}.pt", flush=True)
print("Training finished.", flush=True)
