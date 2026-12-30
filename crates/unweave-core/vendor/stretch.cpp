// A small C face for Signalsmith Stretch, so Rust can use it without generated bindings.
// Sound goes in and out with left and right in turn.

#include <new>

#include "signalsmith-stretch.h"

namespace {

using Stretch = signalsmith::stretch::SignalsmithStretch<float>;

template <class Sample>
struct Channel {
	Sample *samples;
	Sample &operator[](int i) const { return samples[i * 2]; }
};

template <class Sample>
struct Stereo {
	Sample *samples;
	Channel<Sample> operator[](int channel) const { return {samples + channel}; }
};

} // namespace

extern "C" {

// Returns null when there isn't enough memory.
void *unweave_stretch_new(float rate) {
	try {
		// A fixed seed, so the same song comes out the same each time.
		auto *stretch = new Stretch(1);
		stretch->presetDefault(2, rate);
		return stretch;
	} catch (...) {
		return nullptr;
	}
}

void unweave_stretch_free(void *it) { delete static_cast<Stretch *>(it); }

int unweave_stretch_input_latency(const void *it) { return static_cast<const Stretch *>(it)->inputLatency(); }

int unweave_stretch_output_latency(const void *it) { return static_cast<const Stretch *>(it)->outputLatency(); }

void unweave_stretch_transpose(void *it, float semitones, float tonality_limit) {
	static_cast<Stretch *>(it)->setTransposeSemitones(semitones, tonality_limit);
}

// Starts over, as if it had just been given `frames` of sound at this speed.
void unweave_stretch_seek(void *it, const float *in, int frames, double speed) {
	auto *stretch = static_cast<Stretch *>(it);
	stretch->reset();
	stretch->seek(Stereo<const float>{in}, frames, speed);
}

void unweave_stretch_process(void *it, const float *in, int in_frames, float *out, int out_frames) {
	static_cast<Stretch *>(it)->process(Stereo<const float>{in}, in_frames, Stereo<float>{out}, out_frames);
}
}
