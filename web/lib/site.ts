export const REPO = "https://github.com/bluepixel971/appled";
export const DOWNLOAD = `${REPO}/releases/latest/download`;

const unix = (file: string) =>
  `curl -fL -o appled ${DOWNLOAD}/${file}\nchmod +x appled\n./appled`;

export const SYSTEMS = [
  {
    name: "Windows",
    needs: "64-bit Windows. Run it in PowerShell.",
    command: `curl.exe -fL -o appled.exe ${DOWNLOAD}/appled-windows-x64.exe\n.\\appled.exe`,
  },
  { name: "macOS", needs: "Mac with Apple silicon.", command: unix("appled-macos-arm64") },
  { name: "Linux", needs: "64-bit x86.", command: unix("appled-linux-x64") },
];
