#!/usr/bin/env python3
"""Drawing command for a local ComfyUI with Z-Image Turbo (see docs/IMAGES.md).

    IMAGE_COMMAND="python3 examples/comfyui.py" character-chat

COMFYUI_URL   server address (default http://127.0.0.1:8188)
COMFYUI_SEED  fixed seed (default: random)
"""
import json
import os
import random
import sys
import time
import urllib.error
import urllib.parse
import urllib.request

URL = os.environ.get("COMFYUI_URL", "http://127.0.0.1:8188").rstrip("/")
TIMEOUT = 290  # the engine gives up after 5 minutes


def call(path, body=None):
    data = None if body is None else json.dumps(body).encode()
    request = urllib.request.Request(URL + path, data, {"Content-Type": "application/json"})
    try:
        with urllib.request.urlopen(request, timeout=60) as response:
            return response.read()
    except urllib.error.HTTPError as error:
        # ComfyUI explains rejected workflows in the response body.
        raise RuntimeError(f"ComfyUI {error.code}: {error.read().decode(errors='replace')}")
    except urllib.error.URLError as error:
        raise RuntimeError(f"cannot reach ComfyUI at {URL}: {error.reason}")


def workflow(prompt, width, height, seed):
    def node(kind, **inputs):
        return {"class_type": kind, "inputs": inputs}

    return {
        "model": node("UNETLoader", unet_name="z_image_turbo_bf16.safetensors", weight_dtype="default"),
        "clip": node("CLIPLoader", clip_name="qwen_3_4b.safetensors", type="lumina2"),
        "vae": node("VAELoader", vae_name="ae.safetensors"),
        "shift": node("ModelSamplingAuraFlow", model=["model", 0], shift=3.0),
        "positive": node("CLIPTextEncode", clip=["clip", 0], text=prompt),
        "negative": node("ConditioningZeroOut", conditioning=["positive", 0]),
        # The model needs sides that are multiples of 16; the engine accepts another size.
        "latent": node("EmptySD3LatentImage", width=width // 16 * 16, height=height // 16 * 16, batch_size=1),
        "sample": node("KSampler", model=["shift", 0], positive=["positive", 0], negative=["negative", 0],
                       latent_image=["latent", 0], seed=seed, steps=8, cfg=1.0,
                       sampler_name="res_multistep", scheduler="simple", denoise=1.0),
        "decode": node("VAEDecode", samples=["sample", 0], vae=["vae", 0]),
        # PreviewImage writes to the temp folder, so the user's output folder stays clean.
        "save": node("PreviewImage", images=["decode", 0]),
    }


def draw(prompt, width, height, seed):
    """Return the PNG bytes of one picture."""
    job = json.loads(call("/prompt", {"prompt": workflow(prompt, width, height, seed)}))["prompt_id"]
    deadline = time.monotonic() + TIMEOUT
    while time.monotonic() < deadline:
        done = json.loads(call(f"/history/{job}")).get(job)
        if done:
            if done["status"]["status_str"] != "success":
                errors = [m[1].get("exception_message") for m in done["status"]["messages"] if m[0] == "execution_error"]
                raise RuntimeError(f"ComfyUI failed: {errors or done['status']['status_str']}")
            return call("/view?" + urllib.parse.urlencode(done["outputs"]["save"]["images"][0]))
        time.sleep(1)
    raise RuntimeError(f"no picture after {TIMEOUT} seconds")


def main():
    try:
        order = json.load(sys.stdin)
        if order.get("v") != 1:
            raise RuntimeError(f"unsupported request version: {order.get('v')}")
        seed = int(os.environ.get("COMFYUI_SEED") or random.randrange(2**53))
        sys.stdout.buffer.write(draw(order["prompt"], int(order["width"]), int(order["height"]), seed))
    except (RuntimeError, OSError, ValueError, KeyError) as error:
        sys.exit(f"comfyui.py: {error!r}" if isinstance(error, KeyError) else f"comfyui.py: {error}")


if __name__ == "__main__":
    main()
