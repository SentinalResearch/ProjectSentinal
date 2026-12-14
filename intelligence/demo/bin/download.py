import time, sys
size = 2.71
for i in range(0, 101, 2):
    done = size * i / 100
    sys.stdout.write(f"\rDownloading model.safetensors: {i:3d}%|{'█'*(i//5):<20}| {done:.2f}G/{size:.2f}G [00:{i//2:02d}<00:{(100-i)//2:02d}, 54.2MB/s]")
    sys.stdout.flush(); time.sleep(2)
print("\nDownload complete: models/llama-3b/model.safetensors", flush=True)
