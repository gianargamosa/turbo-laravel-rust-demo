import { Controller } from '@hotwired/stimulus';

// Keeps the newest message in view while replies stream in, shows the "Generating" status while
// any reply is still streaming, sends on Enter (Shift+Enter adds a line), and lists the files
// chosen to send, which can be removed before sending.
export default class extends Controller {
    static targets = ['messages', 'input', 'status', 'submit', 'picker', 'files', 'chip'];

    connect() {
        this.observer = new MutationObserver(() => this.refresh());
        this.observer.observe(this.messagesTarget, { childList: true, subtree: true, characterData: true });
        this.refresh();
    }

    disconnect() {
        this.observer.disconnect();
        this.revokePreviews();
    }

    inputTargetConnected(input) {
        this.change({ target: input });
        input.focus();
    }

    submitTargetConnected() {
        this.updateSubmit();
    }

    refresh() {
        this.messagesTarget.scrollTop = this.messagesTarget.scrollHeight;

        if (this.hasStatusTarget) {
            this.statusTarget.hidden = this.messagesTarget.querySelector('turbo-stream-source') === null;
        }
    }

    // Grows the message box with its text, and only enables Send when there's something to send.
    change({ target }) {
        target.style.height = 'auto';
        target.style.height = `${target.scrollHeight}px`;

        this.updateSubmit();
    }

    browse() {
        this.pickerTarget.click();
    }

    // Lists the chosen files, each with a preview if it's an image and a button to remove it.
    attach() {
        this.revokePreviews();
        this.previews = [];

        const chips = Array.from(this.pickerTarget.files, (file, index) => {
            const chip = this.chipTarget.content.firstElementChild.cloneNode(true);
            const remove = chip.querySelector('button');

            chip.querySelector('[data-name]').textContent = file.name;
            remove.dataset.chatIndexParam = index;
            remove.setAttribute('aria-label', (remove.dataset.label ?? 'Remove %{name}').replace('%{name}', file.name));

            if (file.type.startsWith('image/') && URL.createObjectURL) {
                const preview = chip.querySelector('[data-preview]');
                preview.src = URL.createObjectURL(file);
                preview.hidden = false;
                chip.querySelector('[data-icon]').hidden = true;
                this.previews.push(preview.src);
            }

            return chip;
        });

        this.filesTarget.replaceChildren(...chips);
        this.updateSubmit();
    }

    // A file input's files can't be removed one by one, so the rest are put back in a new list.
    remove({ params: { index } }) {
        const files = new DataTransfer();

        Array.from(this.pickerTarget.files)
            .filter((_, position) => position !== index)
            .forEach((file) => files.items.add(file));

        this.pickerTarget.files = files.files;
        this.attach();
        this.inputTarget.focus();
    }

    hasContent() {
        const text = this.hasInputTarget && this.inputTarget.value.trim() !== '';
        const files = this.hasPickerTarget && this.pickerTarget.files.length > 0;

        return text || files;
    }

    updateSubmit() {
        if (this.hasSubmitTarget) {
            this.submitTarget.disabled = !this.hasContent();
        }
    }

    revokePreviews() {
        this.previews?.forEach((url) => URL.revokeObjectURL(url));
    }

    // Sends a suggested question, as if it were typed.
    ask({ params: { question } }) {
        this.inputTarget.value = question;
        this.change({ target: this.inputTarget });
        this.inputTarget.form.requestSubmit();
    }

    submitOnEnter(event) {
        if (event.key !== 'Enter' || event.shiftKey || event.isComposing) {
            return;
        }

        event.preventDefault();

        if (this.hasContent()) {
            event.target.form.requestSubmit();
        }
    }
}
