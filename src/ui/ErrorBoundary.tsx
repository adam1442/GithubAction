import { Component, type ComponentChildren } from 'preact';
import { toast } from './Toasts';

interface Props { label: string; children?: ComponentChildren; floating?: boolean; onReset?(): void }
interface State { err: Error | null }

/** Keeps a crash in one chrome surface (settings, git dock, menus…) from taking the whole window down. */
export class ErrorBoundary extends Component<Props, State> {
  state: State = { err: null };

  componentDidCatch(err: unknown): void {
    const e = err instanceof Error ? err : new Error(String(err));
    this.setState({ err: e });
    toast(`${this.props.label} hit a problem and was reset`, 'danger', { once: `eb-${this.props.label}`, duration: 4200 });
  }

  private reset = (): void => {
    this.props.onReset?.();
    this.setState({ err: null });
  };

  render() {
    const { err } = this.state;
    if (!err) return this.props.children;
    return (
      <div class={`eb${this.props.floating ? ' is-floating' : ''}`} role="alert">
        <div class="eb-card">
          <strong>{this.props.label} stopped unexpectedly</strong>
          <p>{err.message || 'Unknown error'}</p>
          <button class="eb-btn" onClick={this.reset}>{this.props.onReset ? 'Close' : 'Retry'}</button>
        </div>
      </div>
    );
  }
}
