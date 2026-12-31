# Running llama.cpp on another computer

In development the agents use the `stub` provider, which returns a fixed reply. To get real replies, run llama.cpp on a computer with a capable GPU and point Thor at it over your home network.

These instructions use `gemma-4-12B-it` at Q4_0. The first start downloads 7.2 GB. The model runs fastest when it fits entirely in GPU memory, which takes the 7.2 GB plus room for the context. Otherwise llama.cpp keeps part of it in system memory and replies more slowly.

> **Keep the server on a trusted network.** Thor does not send an API key to llama.cpp, so anyone who can reach the port can use the model. Do not forward the port on your router, and do not set `--api-key`, or Thor's requests will be rejected.

## 1. Start the server

Follow the section for the computer that will run the model. Each one serves on port 8090. Stop the server with Ctrl+C to free the GPU, for example before playing a game.

### Windows

In PowerShell, install one build:

```powershell
winget install --id ggml.llamacpp --exact         # Vulkan: AMD, Intel or NVIDIA
winget install --id ggml.llamacpp.cuda13 --exact  # CUDA 13: NVIDIA only
```

Open a new terminal so that `llama-server` is on the `PATH`, then start it:

```powershell
llama-server -hf ggml-org/gemma-4-12B-it-GGUF -hff gemma-4-12B-it-Q4_0.gguf --no-mmproj --alias gemma-4-12B-it --host 0.0.0.0 --port 8090 --ctx-size 16384 --parallel 1 --reasoning off --cache-ram 2048
```

Allow the port through the firewall once, from PowerShell opened as administrator:

```powershell
New-NetFirewallRule -DisplayName "llama.cpp" -Direction Inbound -Protocol TCP -LocalPort 8090 -Action Allow -Profile Private -RemoteAddress LocalSubnet
```

The rule applies only when Windows treats your network as private. Check this under Settings > Network & internet, in the properties of your connection.

### Linux

This uses Docker, because the images include the GPU libraries. Pick the image and device flags for your GPU:

| GPU | `IMAGE` | `DEVICES` |
|---|---|---|
| NVIDIA | `server-cuda` | `--gpus all` |
| AMD (ROCm) | `server-rocm` | `--device /dev/kfd --device /dev/dri` |
| AMD or Intel (Vulkan) | `server-vulkan` | `--device /dev/dri` |
| None | `server` | leave empty |

NVIDIA cards also need the [NVIDIA Container Toolkit](https://docs.nvidia.com/datacenter/cloud-native/container-toolkit/latest/install-guide.html).

```sh
IMAGE=server-cuda
DEVICES="--gpus all"

docker run --rm -it --name llama $DEVICES \
  -p 8090:8080 \
  -v llama_models:/models -e LLAMA_CACHE=/models \
  ghcr.io/ggml-org/llama.cpp:$IMAGE \
  -hf ggml-org/gemma-4-12B-it-GGUF -hff gemma-4-12B-it-Q4_0.gguf --no-mmproj \
  --alias gemma-4-12B-it --host 0.0.0.0 --port 8080 \
  --ctx-size 16384 --parallel 1 --reasoning off --cache-ram 2048
```

Ports published by Docker bypass `ufw` rules. To accept connections on one network interface only, put its address in front of the port: `-p 192.168.1.50:8090:8080`.

### macOS

Homebrew has prebuilt packages for Apple Silicon, which use the GPU through Metal. On an Intel Mac it compiles from source.

```sh
brew install llama.cpp

llama-server \
  -hf ggml-org/gemma-4-12B-it-GGUF -hff gemma-4-12B-it-Q4_0.gguf --no-mmproj \
  --alias gemma-4-12B-it --host 0.0.0.0 --port 8090 \
  --ctx-size 16384 --parallel 1 --reasoning off --cache-ram 2048
```

If macOS asks whether to accept incoming connections, choose Allow. The Mac must stay awake while Thor uses it; prefix the command with `caffeinate -i` to prevent idle sleep.

### What the options do

| Option | Reason |
|---|---|
| `--no-mmproj` | Skips the image model, which Thor does not use |
| `--host 0.0.0.0` | Accepts connections from other computers; the default is this one only |
| `--ctx-size 16384` | Room for the prompt and the reply. Lower it if memory runs out |
| `--parallel 1` | One slot, so every request reuses the same prompt cache |
| `--reasoning off` | Replies directly, without spending tokens on thinking first |
| `--cache-ram 2048` | Limits the prompt cache in system memory to 2 GiB |

## 2. Check the connection

Find the server's local IP address:

- Windows: `ipconfig`
- Linux: `hostname -I`
- macOS: `ipconfig getifaddr en0` (`en0` is usually Wi-Fi)

From the computer that runs Thor, replacing the example address:

```sh
curl http://192.168.1.50:8090/health
```

`{"status":"ok"}` means the model is ready.

- **503:** the model is still loading.
- **Connection refused:** the server is not running, is still downloading the model, or was started without `--host 0.0.0.0`.
- **Timeout:** usually a firewall, a wrong address, or a computer that is asleep.

Reserve the address in your router's DHCP settings so that it does not change.

## 3. Point Thor at it

Create `config/development.local.yaml`. Git ignores this file, and Loco merges it over `config/development.yaml`.

```yaml
settings:
  ai:
    provider:
      kind: llama_cpp
      base_url: http://192.168.1.50:8090/v1
      model: gemma-4-12B-it
      max_tokens: 2048
      # Raise this if the model runs on a CPU.
      timeout_secs: 300
```

If the file already exists, add the `ai` block under its `settings` key. Then ask an agent something:

```sh
cargo loco task agent:ask agent:trainer prompt:"How should I start?"
```

The last line of the output starts with `[llama_cpp]`. If it starts with `[stub]`, the override was not loaded.

To go back to the stub, delete the `ai` block from `config/development.local.yaml`.
