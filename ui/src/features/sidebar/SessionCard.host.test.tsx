// S-VM-10: distinguish workstreams in one project by their exact registered host.
import { act, screen } from "@testing-library/react";
import { expect, test, vi } from "vitest";
import { useHosts } from "../../state/hosts";
import { mkSession } from "../../test/factories";
import { renderWithApi } from "../../test/render";
import { SessionCard } from "./SessionCard";

test.each(["detailed", "compact"] as const)("%s remote cards show exact host identity and old rows retain a fallback", layout => {
  renderWithApi(<>
    {["ssh:one", "ssh:two", "ssh:old"].map((host_id, index) => <SessionCard key={host_id} session={mkSession({ id: String(index), host_id, title: `Stream ${index}` })} layout={layout} onOpen={vi.fn()} onContextMenu={vi.fn()} />)}
  </>);
  act(() => useHosts.setState({ hosts: ["one", "two"].map(target => ({ id: `ssh:${target}`, kind: "ssh", name: "Build", distro: null, enabled: true, target, work_root: "/srv/worktrees" })) }));
  expect(screen.getByRole("button", { name: /Stream 0/ })).toHaveTextContent("Build · ssh:one");
  expect(screen.getByRole("button", { name: /Stream 1/ })).toHaveTextContent("Build · ssh:two");
  expect(screen.getByRole("button", { name: /Stream 2/ })).toHaveTextContent("ssh:old");
});
