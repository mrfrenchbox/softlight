# Recreates the small HAP clips and ffmpeg's own decode of them, used by
# the tests of sl-hap. The tests never run ffmpeg: they read the files this
# script wrote, which are committed next to it.
#
# Usage (Windows PowerShell 5.1 or PowerShell 7 on macOS):
#   powershell -ExecutionPolicy Bypass -File make-clips.ps1 [-Ffmpeg <path>]
#
# Needs an ffmpeg with the `hap` encoder (ffmpeg 9.0.2 was used).
# The clips are a few frames of ffmpeg's moving test pattern (testsrc2).
# Clips with alpha get a moving alpha ramp. The reference files (`.rgba`)
# are ffmpeg's decode of every frame, RGBA 8 bits, frames one after the
# other, top row first.

param(
    [string]$Ffmpeg = "ffmpeg"
)

$ErrorActionPreference = "Stop"
Set-Location -Path $PSScriptRoot

# Four frames at 10 images/s, 64 x 48 pixels (16 x 12 blocks of 4 x 4).
$Small = "testsrc2=size=64x48:rate=10:duration=0.4"
# Six frames, 128 x 96 pixels: a bigger texture split in four chunks.
$Large = "testsrc2=size=128x96:rate=10:duration=0.6"
# Alpha that moves with the frame number (N) and changes across the picture.
$AlphaRamp = "format=rgba,geq=r='r(X,Y)':g='g(X,Y)':b='b(X,Y)':a='clip(X*4+N*40-Y*2,0,255)'"
# Frames at 0, 0.1, 0.2 and 0.4 s: the third frame lasts twice as long.
$Uneven = "setpts='if(lt(N,3),N,N+1)*0.1/TB'"

function Invoke-Ffmpeg {
    param([string[]]$Arguments)
    & $Ffmpeg -hide_banner -loglevel error -y @Arguments
    if ($LASTEXITCODE -ne 0) {
        throw "ffmpeg failed: $($Arguments -join ' ')"
    }
}

function New-Clip {
    param([string]$Name, [string]$Source, [string]$Filter, [string[]]$Codec)
    $arguments = @("-f", "lavfi", "-i", $Source)
    if ($Filter) {
        $arguments += @("-vf", $Filter)
    }
    $arguments += @("-c:v", "hap") + $Codec + @($Name)
    Invoke-Ffmpeg $arguments
}

function New-Reference {
    param([string]$Clip, [string]$Name)
    Invoke-Ffmpeg @("-i", $Clip, "-f", "rawvideo", "-pix_fmt", "rgba", $Name)
}

# ffmpeg's encoder always stores the chroma of HAP Q at scale 1; Vidvox's
# encoder also uses 2 and 4. This gives the blocks of a one-frame HAP Q
# clip, stored without Snappy, the scales 1, 2 and 4 in turn: the scale is
# the blue (low 5 bits) of both end colours of a BC3 block, 0, 1 or 3 for
# the values 0, 8 or 24 of an 8-bit channel.
function Set-ChromaScales {
    param([string]$Name)
    $path = Join-Path $PSScriptRoot $Name
    $bytes = [IO.File]::ReadAllBytes($path)
    # Section header of the only frame: no short size, type AF (stored,
    # scaled YCoCg), then the size on 4 bytes: 64 x 48 pixels make 16 x 12
    # blocks of 16 bytes, 3072.
    $header = @(0, 0, 0, 0xAF, 0, 0x0C, 0, 0)
    $start = -1
    for ($i = 0; $i -lt $bytes.Length - $header.Length -and $start -lt 0; $i++) {
        $same = $true
        for ($j = 0; $j -lt $header.Length; $j++) {
            $same = $same -and ($bytes[$i + $j] -eq $header[$j])
        }
        if ($same) {
            $start = $i + $header.Length
        }
    }
    if ($start -lt 0) {
        throw "no stored HAP Q frame in $Name"
    }
    $codes = @(0, 1, 3)
    for ($block = 0; $block -lt 16 * 12; $block++) {
        foreach ($colour in @(8, 10)) {
            $at = $start + 16 * $block + $colour
            $bytes[$at] = ($bytes[$at] -band 0xE0) -bor $codes[$block % 3]
        }
    }
    [IO.File]::WriteAllBytes($path, $bytes)
}

# HAP (BC1): the three second-stage compressors give the same texture.
New-Clip "hap-none.mov" $Small "" @("-format", "hap", "-compressor", "none")
New-Clip "hap-snappy.mov" $Small "" @("-format", "hap", "-compressor", "snappy")
New-Clip "hap-chunks.mov" $Small "" @("-format", "hap", "-compressor", "snappy", "-chunks", "4")
New-Reference "hap-none.mov" "hap.rgba"

# HAP Alpha (BC3). ffmpeg ignores -chunks without Snappy: chunks left
# uncompressed are only tested on frames built by hand.
New-Clip "hap-alpha.mov" $Small $AlphaRamp @("-format", "hap_alpha")
New-Clip "hap-alpha-none.mov" $Small $AlphaRamp @("-format", "hap_alpha", "-compressor", "none")
New-Clip "hap-alpha-chunks.mov" $Small $AlphaRamp @("-format", "hap_alpha", "-chunks", "4")
New-Reference "hap-alpha.mov" "hap-alpha.rgba"

# HAP Q (BC3 holding scaled YCoCg).
New-Clip "hap-q.mov" $Small "" @("-format", "hap_q")
New-Reference "hap-q.mov" "hap-q.rgba"
New-Clip "hap-q-scaled.mov" $Small "" @("-frames:v", "1", "-format", "hap_q", "-compressor", "none")
Set-ChromaScales "hap-q-scaled.mov"
New-Reference "hap-q-scaled.mov" "hap-q-scaled.rgba"
New-Clip "hap-q-128x96.mov" $Large "" @("-format", "hap_q")
New-Clip "hap-q-chunks-128x96.mov" $Large "" @("-format", "hap_q", "-chunks", "4")

# Containers and timing: index before the data (faststart), an `.mp4` with
# the ISO brand (ffmpeg's mp4 muxer refuses HAP, so the QuickTime muxer
# writes it), and uneven frame durations on a 1/600 s time scale.
New-Clip "hap-faststart.mov" $Small "" @("-format", "hap", "-movflags", "+faststart")
New-Clip "hap-isom.mp4" $Small "" @("-format", "hap", "-f", "mov", "-brand", "isom")

# Layouts the crate does not play as they are: frames in fragments (left
# to ffmpeg), and an edit list that delays the start (said, not applied).
New-Clip "hap-fragmented.mov" $Small "" @("-format", "hap", "-movflags", "+frag_keyframe+empty_moov")
Invoke-Ffmpeg @("-itsoffset", "0.2", "-i", "hap-snappy.mov", "-c", "copy", "hap-delayed.mov")
New-Clip "hap-uneven.mov" $Small $Uneven @("-format", "hap", "-fps_mode", "passthrough", "-video_track_timescale", "600")

Get-ChildItem -File | Where-Object { $_.Extension -ne ".ps1" -and $_.Name -ne ".gitattributes" } |
    Format-Table Name, Length -AutoSize
