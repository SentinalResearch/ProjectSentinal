// sentinal-engine: loads one model and answers "which line?" questions.
//
//   sentinal-engine --model FILE [--threads N] [--gpu]
//
// It opens no port and reads no other file. `sentinal think run` starts it and
// talks to it over standard input and output:
//
//   in   start HEAD TAIL\n<HEAD bytes><TAIL bytes>   the text around every question
//   out  ready
//   in   ask SIZE LINES\n<SIZE bytes>                one question, about LINES lines
//   out  line N                                     N is 0 to LINES
//   out  error TEXT                                 this question has no answer
//
// The text before the questions is read once and its state is kept. The answer
// can only be a number: nothing else the model would say is ever produced.
// Questions hold terminal output, so nothing is logged and markers of the chat
// format inside them count as plain text.

#include "ggml-backend.h"
#include "llama.h"

#include <algorithm>
#include <array>
#include <chrono>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <string>
#include <unistd.h>
#include <vector>

namespace {

using Clock = std::chrono::steady_clock;
using Tokens = std::vector<llama_token>;

constexpr int CONTEXT = 12288;
constexpr int BATCH = 512;
constexpr size_t MAX_TEXT = 1 << 20;
constexpr long MAX_LINES = 100000;
constexpr auto ANSWER_DEADLINE = std::chrono::seconds(20);

// Stops a computation that takes too long, or whose reader is gone.
struct Watch {
    pid_t parent = getppid();
    Clock::time_point deadline = Clock::time_point::max();
    bool over() const { return getppid() != parent || Clock::now() > deadline; }
};

struct Engine {
    llama_model *model = nullptr;
    llama_context *context = nullptr;
    llama_batch_ext *batch = nullptr;
    const llama_vocab *vocab = nullptr;
    std::array<llama_token, 10> digits{};
    Tokens tail;
    size_t head_size = 0;
    std::vector<uint8_t> kept;
    Watch watch;

    ~Engine() {
        if (batch) llama_batch_ext_free(batch);
        if (context) llama_free(context);
        if (model) llama_model_free(model);
    }

    // `markers`: whether the chat format's own markers are recognised.
    Tokens tokens(const std::string &text, bool markers) const {
        Tokens found(text.size() + 8);
        const int count = llama_tokenize(vocab, text.data(), static_cast<int32_t>(text.size()), found.data(),
                                         static_cast<int32_t>(found.size()), false, markers);
        found.resize(static_cast<size_t>(std::max(count, 0)));
        return found;
    }

    // Read `text`, which starts at position `at`. Only the last token's
    // prediction is computed, and only when `last` is set.
    bool read(const Tokens &text, size_t at, bool last) {
        for (size_t start = 0; start < text.size(); start += BATCH) {
            const size_t end = std::min(text.size(), start + BATCH);
            llama_batch_ext_clear(batch);
            for (size_t i = start; i < end; i++) {
                const int32_t index = llama_batch_ext_add_token(batch, 0, text[i]);
                const auto position = static_cast<llama_pos>(at + i);
                if (index < 0 || !llama_batch_ext_set_pos(batch, index, &position)) return false;
                llama_batch_ext_set_output_logits(batch, index, last && i + 1 == text.size());
            }
            if (watch.over() || llama_process(context, LLAMA_PROCESS_TYPE_DECODE, batch) != 0) return false;
        }
        return true;
    }

    const char *load(const std::string &file, int threads, bool gpu) {
        auto how = llama_model_default_params();
        static ggml_backend_dev_t none[] = {nullptr};
        how.n_gpu_layers = gpu ? 99 : 0;
        if (!gpu) how.devices = none;
        model = llama_model_load_from_file(file.c_str(), how);
        if (!model) return "the model file cannot be loaded";
        vocab = llama_model_get_vocab(model);
        for (int digit = 0; digit < 10; digit++) {
            const Tokens found = tokens(std::string(1, static_cast<char>('0' + digit)), false);
            if (found.size() != 1) return "this model does not write numbers digit by digit";
            digits[static_cast<size_t>(digit)] = found[0];
        }
        auto room = llama_context_default_params();
        room.n_ctx = CONTEXT;
        room.n_batch = BATCH;
        room.n_ubatch = BATCH;
        room.n_threads = threads;
        room.n_threads_batch = threads;
        room.abort_callback = [](void *watch) { return static_cast<Watch *>(watch)->over(); };
        room.abort_callback_data = &watch;
        context = llama_init_from_model(model, room);
        if (!context) return "there is not enough memory for the model";
        batch = llama_batch_ext_init(context);
        return batch ? nullptr : "there is not enough memory for the model";
    }

    const char *start(const std::string &head, const std::string &end) {
        const Tokens text = tokens(head, true);
        tail = tokens(end, true);
        head_size = text.size();
        if (text.empty() || tail.empty() || text.size() + tail.size() > CONTEXT / 2) return "the instruction has a wrong size";
        llama_memory_clear(llama_get_memory(context), true);
        if (!read(text, 0, false)) return "the instruction could not be read";
        kept.resize(llama_state_seq_get_size(context, 0));
        return llama_state_seq_get_data(context, kept.data(), kept.size(), 0) == kept.size() ? nullptr
                                                                                          : "the instruction could not be kept";
    }

    // The number the model gives for `question`, at most `lines`.
    const char *ask(const std::string &question, long lines, long &number) {
        Tokens text = tokens(question, false);
        text.insert(text.end(), tail.begin(), tail.end());
        if (head_size + text.size() + 8 > CONTEXT) return "the question is too long";
        llama_memory_clear(llama_get_memory(context), true);
        if (llama_state_seq_set_data(context, kept.data(), kept.size(), 0) == 0) return "the instruction was lost";
        if (!read(text, head_size, true)) return "it took too long";
        size_t at = head_size + text.size();
        number = 0;
        for (bool first = true;; first = false) {
            const float *scores = llama_get_logits_ith(context, -1);
            if (!scores) return "no prediction";
            int best = -1;
            for (int digit = 0; digit < 10; digit++) {
                if (number * 10 + digit > lines) continue;
                if (best < 0 || scores[digits[static_cast<size_t>(digit)]] > scores[digits[static_cast<size_t>(best)]]) best = digit;
            }
            // A number has at least one digit, and none after a first 0.
            if (best < 0 || (!first && number == 0)) return nullptr;
            const llama_token next = digits[static_cast<size_t>(best)];
            if (!first) {
                const float *top = std::max_element(scores, scores + llama_vocab_n_tokens(vocab));
                if (*top > scores[next]) return nullptr;
            }
            number = number * 10 + best;
            if (number * 10 > lines) return nullptr;
            if (!read({next}, at++, true)) return "it took too long";
        }
    }
};

bool read_text(size_t size, std::string &text) {
    if (size > MAX_TEXT) return false;
    text.resize(size);
    return size == 0 || std::fread(text.data(), 1, size, stdin) == size;
}

void say(const std::string &text) {
    std::fwrite(text.data(), 1, text.size(), stdout);
    std::fputc('\n', stdout);
    std::fflush(stdout);
}

int fail(const char *reason) {
    say(std::string("error ") + reason);
    return 1;
}

} // namespace

int main(int count, char **words) {
    std::string file;
    int threads = 4;
    bool gpu = false;
    for (int i = 1; i < count; i++) {
        const std::string word = words[i];
        if (word == "--gpu") {
            gpu = true;
        } else if (word == "--model" && i + 1 < count) {
            file = words[++i];
        } else if (word == "--threads" && i + 1 < count) {
            threads = std::clamp(std::atoi(words[++i]), 1, 64);
        } else {
            std::fprintf(stderr, "usage: sentinal-engine --model FILE [--threads N] [--gpu]\n");
            return 2;
        }
    }
    if (file.empty()) {
        std::fprintf(stderr, "usage: sentinal-engine --model FILE [--threads N] [--gpu]\n");
        return 2;
    }

    llama_log_set([](ggml_log_level, const char *, void *) {}, nullptr);
    llama_backend_init();
    Engine engine;
    if (const char *reason = engine.load(file, threads, gpu)) return fail(reason);

    char line[64];
    bool started = false;
    while (std::fgets(line, sizeof line, stdin)) {
        size_t size = 0;
        size_t more = 0;
        if (std::sscanf(line, "start %zu %zu", &size, &more) == 2) {
            std::string head;
            std::string tail;
            if (!read_text(size, head) || !read_text(more, tail)) return fail("the message is cut off");
            engine.watch.deadline = Clock::time_point::max();
            if (const char *reason = engine.start(head, tail)) return fail(reason);
            started = true;
            say("ready");
        } else if (started && std::sscanf(line, "ask %zu %zu", &size, &more) == 2 && more <= MAX_LINES) {
            std::string question;
            if (!read_text(size, question)) return fail("the message is cut off");
            engine.watch.deadline = Clock::now() + ANSWER_DEADLINE;
            long number = 0;
            const char *reason = engine.ask(question, static_cast<long>(more), number);
            say(reason ? std::string("error ") + reason : "line " + std::to_string(number));
        } else {
            return fail("unknown message");
        }
    }
    return 0;
}
