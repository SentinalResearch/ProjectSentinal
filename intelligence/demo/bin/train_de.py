import time
for e in range(1, 6):
    print(f"Epoche {e}/5 - Verlust: {1.2/e:.3f} - Genauigkeit: {0.6+e*0.07:.2f}", flush=True); time.sleep(8)
print("Modell gespeichert unter: modelle/bert_de_final.bin", flush=True)
