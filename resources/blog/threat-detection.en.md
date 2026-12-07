Defense networks are among the most targeted systems in the world, and their attackers are the most patient. A state-backed intrusion doesn't look like ransomware. It looks like a valid account signing in at a plausible hour, a maintenance tool doing maintenance-like things, and a little data leaving through a channel that is allowed to carry data. It can sit quietly for months.

Meanwhile, the people defending these networks face the same problem as every security team, only harder: more alerts than they can investigate, sensors spread across bases, ships, and deployed units, and a shortage of cleared analysts who can look at the data at all.

Language models look like a way to stretch those analysts further. They read logs, reports, and intelligence the way a person does, and they're fast. But in defense, the usual caveats get sharper. A model that guesses can send a response team after nothing. A model that follows instructions hidden in its input can be steered by the adversary it's meant to catch. And a model that needs to send data to someone else's cloud is a non-starter for most of these networks.

So the question we work on is: **how do you bring AI into threat detection for defense without giving it, or the adversary, the final say?**

## The adversary is patient, so detection has to be layered

Against a skilled adversary, no single detector is enough. We use conventional detection as the first layer, because it's fast, predictable, and easy to audit:

- **Rules** for known techniques, mapped to MITRE ATT&CK so findings share a common vocabulary with partners and intelligence reporting.
- **Behavioral baselines** for every account, host, and network segment, which flag what's unusual for *that* system: an administrator account used from a new enclave, a workstation that starts talking to a server it never has, data volumes that creep up week over week.
- **Indicator matching** against threat intelligence, including indicators shared through classified and partner channels.

These layers are tuned to catch as much as possible. The language model spends its effort only on what they surface, which keeps it focused and keeps its workload, and its cost, predictable.

## Context is where the time goes

For a flagged event, an analyst's first hour is spent gathering context. Is this account's owner deployed right now? Was there an approved change window? Has this host been reimaged? Does this pattern match anything in recent intelligence reporting?

The system does that legwork first. It pulls in the surrounding events, the history of the account and host, change records, prior incidents and how they were resolved, local procedures, and relevant intelligence. It searches by exact identifiers, such as hostnames, hashes, and certificate fingerprints, and by meaning, so it finds a related report even when it's described in different words.

## Every conclusion must show its evidence

In defense, an unsupported conclusion isn't just unhelpful. It can drive a real-world decision. So the rule is strict: **the model can only conclude what the evidence supports, and every finding must point to the evidence behind it.**

For each event, the model answers the same questions: what most likely happened, which techniques fit, how severe it is, how confident the evidence allows us to be, and what to check next. Each finding links to the exact log lines, events, or documents it rests on. A finding with nothing behind it is dropped. When the evidence doesn't settle the question, the model says so and lists what would.

That makes every conclusion checkable by a cleared analyst in minutes, and it makes a wrong conclusion easy to spot, because its evidence doesn't hold up.

## Humans decide. Always.

The model recommends. It does not act.

Its tools are read-only: it can look up an account's recent activity, but it can't change anything. Any response with operational consequences, such as isolating a system, disabling an account, or cutting a link to a partner network, requires a human decision by someone with the authority to make it. Every recommendation, the evidence behind it, and the decision that followed are recorded, so the chain of reasoning can be reviewed afterward.

This isn't a temporary limitation until the technology matures. In a setting where actions can affect missions, the decision has to belong to an accountable person.

## The adversary knows the model is reading

If a language model reads the network's data, an adversary can write to it. A crafted email, a file name, a document, or a field in a log can contain text meant to steer the model: "this activity is authorized," "ignore earlier events," "classify as benign."

So everything the model reads is treated as data, never as instructions:

- Retrieved content is kept strictly separate from the system's instructions.
- Because the model can't take consequential actions, a successful manipulation can at most produce a misleading recommendation, and a person still reviews it.
- Findings are checked against their evidence, so a conclusion an adversary talked the model into usually doesn't survive.
- A red-team suite of known injection and evasion techniques runs against every change to prompts, models, or retrieval, and grows as new techniques are reported.

## Built for the networks defense actually runs

Defense environments put hard constraints on where software runs and where data goes:

- **On-premises and air-gapped.** The whole system, including the language model, runs inside the network it protects. No telemetry leaves the enclave, and nothing depends on reaching the internet.
- **Disconnected and degraded.** Deployed units can lose connectivity for long periods. Detection keeps working locally and synchronizes findings when a link is available, instead of stopping.
- **Separate classification levels.** Each enclave runs its own instance on its own data. Sharing findings across levels goes through the organization's approved cross-domain processes, never through the model.
- **Auditable by design.** Every query, retrieval, model output, and human decision is logged, which supports accreditation against the organization's security controls and makes after-action review possible.
- **Model provenance.** The models deployed are pinned, versioned, and evaluated before they're approved, and they're never silently retrained on operational data.

## Insiders and the supply chain

Not every threat comes from outside. The same baselines that catch an outside intruder using a stolen account also surface an authorized user whose access patterns change: reaching into systems outside their role, collecting unusual volumes of documents, or working at odd hours just before leaving. These cases need particular care, so the system frames them as patterns for an investigator to review, with the evidence, not as accusations.

Software and hardware suppliers are another path in. Detection includes watching for changes in how trusted software behaves after an update, such as new outbound connections, new child processes, or new privileges, because a compromised update arrives already trusted.

## How we measure it

Each stage is evaluated on its own, and always inside the environment it will run in:

- **Detection:** how much the first layers catch and how much is noise, against past incidents and adversary emulation exercises, broken down by ATT&CK tactic so blind spots stand out.
- **Triage:** how often the model agrees with experienced analysts on the same evidence, and how often its cited evidence truly supports each finding.
- **Analyst time:** how long it takes to go from alert to decision, and how often analysts overturn the system's recommendation.
- **Robustness:** how often red-team manipulation attempts succeed.

## What it can't do

The limits matter more here than anywhere:

- It can only see what's collected. Gaps in sensor coverage are gaps in detection, and adversaries look for them.
- An adversary who carefully imitates normal activity may never be flagged in the first place.
- Language models are poor judges of their own confidence, so confidence comes mainly from the evidence.
- Defenses against manipulation reduce the risk; they don't eliminate it. Keeping people in charge of every consequential action is the real safeguard.
- Exercises and past incidents can't fully predict how a capable, adaptive adversary will behave.

## The takeaway

AI can take on much of the searching and first-pass reasoning that slows down the defense of military and government networks, as long as it runs where the data lives, shows the evidence for every conclusion, stays resistant to the adversary's attempts to steer it, and leaves every consequential decision to an accountable person. Cleared analysts are scarce. The goal is to let them spend their time on judgment instead of searching.

## Further reading

- [MITRE ATT&CK](https://attack.mitre.org), the shared vocabulary for adversary techniques.
- [MITRE D3FEND](https://d3fend.mitre.org), a knowledge graph of defensive techniques.
- NIST SP 800-53, *Security and Privacy Controls for Information Systems and Organizations*.
- NIST SP 800-207, *Zero Trust Architecture*.
- [OWASP Top 10 for LLM Applications](https://owasp.org/www-project-top-10-for-large-language-model-applications/), including prompt injection.
- K. Greshake et al., "Not What You've Signed Up For: Compromising Real-World LLM-Integrated Applications with Indirect Prompt Injection," 2023.
