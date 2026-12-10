using Windows.Media.Core;
using Windows.Media.Playback;
using Windows.Media.SpeechSynthesis;

namespace JarvisTerminal;

/// <summary>Đọc to bằng giọng của Windows (Windows.Media.SpeechSynthesis). Báo `Ended` khi đọc xong hoặc bị dừng.</summary>
public sealed class Speech
{
    private readonly SpeechSynthesizer _synth = new();
    private readonly MediaPlayer _player = new();
    private int _version;
    public event Action? Ended;

    public Speech()
    {
        _player.MediaEnded += (_, _) => Ended?.Invoke();
        _player.MediaFailed += (_, _) => Ended?.Invoke();
    }

    /// <summary>Tên giọng sẽ dùng cho ngôn ngữ này, hoặc null nếu máy chưa cài giọng nào của ngôn ngữ đó.</summary>
    public static VoiceInformation? VoiceFor(string lang) =>
        SpeechSynthesizer.AllVoices.FirstOrDefault(v => v.Language.StartsWith(lang, StringComparison.OrdinalIgnoreCase));

    public async void Speak(string text, string lang, float rate, float volume)
    {
        Stop();
        int my = ++_version;
        try
        {
            var voice = VoiceFor(lang);
            if (voice != null) _synth.Voice = voice;
            // Cài đặt 0,5 = tốc độ bình thường của Windows.
            _synth.Options.SpeakingRate = Math.Clamp(1.0 + (rate - 0.5) * 2.5, 0.5, 3.0);
            var stream = await _synth.SynthesizeTextToStreamAsync(text);
            if (my != _version) return;
            _player.Volume = Math.Clamp(volume, 0f, 1f);
            _player.Source = MediaSource.CreateFromStream(stream, stream.ContentType);
            _player.Play();
        }
        catch
        {
            Ended?.Invoke();
        }
    }

    public void Stop()
    {
        _version++;
        _player.Pause();
        _player.Source = null;
    }
}
