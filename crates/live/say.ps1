param($list, $out)
Add-Type -AssemblyName System.Speech
$f = New-Object System.Speech.AudioFormat.SpeechAudioFormatInfo(16000, [System.Speech.AudioFormat.AudioBitsPerSample]::Sixteen, [System.Speech.AudioFormat.AudioChannel]::Mono)
$n = 0
foreach ($t in Get-Content $list -Encoding UTF8) { foreach ($v in 'David','Zira') {
  $s = New-Object System.Speech.Synthesis.SpeechSynthesizer; $s.SelectVoice("Microsoft $v Desktop"); $s.Rate = 1
  $s.SetOutputToWaveFile("$out\$n-$v.wav", $f); $s.Speak($t); $s.Dispose() }; $n++ }
