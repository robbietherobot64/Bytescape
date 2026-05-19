import re

with open("bytescape/src-tauri/src/commands/import.rs", "r") as f:
    text = f.read()

# Remove the 3. Try Forums block from get_timeline
start_str = "    // ── 3. Try Forums (Lemmy, mbin, PieFed) ──"
end_str = "    all_posts.extend(forum_posts);"

if start_str in text and end_str in text:
    start_idx = text.find(start_str)
    end_idx = text.find(end_str) + len(end_str)
    text = text[:start_idx] + text[end_idx:]

with open("bytescape/src-tauri/src/commands/import.rs", "w") as f:
    f.write(text)
