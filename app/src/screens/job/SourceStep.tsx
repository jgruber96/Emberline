/*
 * The first step of a job: what it starts from.
 *
 * One of four kinds of source, and for three of them a picture file. The
 * engine opens the file and says what it is; this screen shows that, and
 * shows the engine's refusal when it refuses.
 */

import { Banner, Button, Fact, Progress, Section, sentence } from "../../components/controls";
import { Icon, type IconName } from "../../components/icons";
import { Screen } from "../../components/Screen";
import { pictureUrl, type PictureSource, type SourceKind } from "../../lib/engine";
import { number, sizePx } from "../../lib/format";
import { navigate } from "../../lib/route";
import { useLoaded } from "../../state/app";
import { cancelOpening, choosePicture, chooseSource, useJob } from "../../state/job";

const KIND_ICON: Record<SourceKind, IconName> = { photo: "photo", clip_art: "shapes", text: "text", drawing: "pencil" };

const FORMAT: Record<PictureSource["format"], string> = { png: "PNG", jpeg: "JPEG", heic: "HEIC" };

/** The last part of a path, for showing. */
const fileName = (path: string): string => path.split(/[\\/]/).pop() || path;

/** What the reader found out about a picture file. */
export function PictureFacts({ picture }: { picture: PictureSource }) {
  const profile = picture.color_profile;
  return (
    <div className="picture-facts">
      <img className="thumbnail" src={pictureUrl(picture.thumbnail)} width={picture.thumbnail.size_px.width} height={picture.thumbnail.size_px.height} alt={`A small copy of ${picture.file_name}`} draggable={false} />
      <dl className="facts">
        <Fact name="File">
          <strong>{picture.file_name}</strong>
        </Fact>
        <Fact name="Kind">
          {FORMAT[picture.format]}, {picture.layout}
        </Fact>
        <Fact name="Size">
          {sizePx(picture.size_px)} ({number(picture.megapixels, 1)} megapixels)
        </Fact>
        {picture.alpha && <Fact name="Transparency">{picture.opaque ? "Has an alpha channel, opaque everywhere" : "Partly see-through"}</Fact>}
        <Fact name="Orientation">{picture.orientation === "upright" ? "Stored upright" : picture.format === "heic" ? "Stood upright, as the file asks" : "Stood upright, as the file's orientation tag asks"}</Fact>
        <Fact name="Colour profile">{profile.profile === "none" ? "None declared; read as sRGB" : profile.profile === "srgb" ? "sRGB" : `${profile.name}; read as sRGB, not converted`}</Fact>
      </dl>
    </div>
  );
}

export function SourceStep() {
  const { choices, profile } = useLoaded();
  const job = useJob();
  const kind = choices.source_kinds.find((each) => each.id === job.source);
  const software = profile.profile.control_software;

  return (
    <Screen
      title="What are you starting from?"
      lead={`${__APP_NAME__} turns a photo, a logo, a name or a drawing into a file that engraves well the first time. It prepares the artwork; ${software} runs the laser.`}
      footer={
        <>
          <span className="spacer" />
          <Button primary disabled={!job.draft} onClick={() => navigate({ screen: "job", step: "material" })}>
            Next: material and object
          </Button>
        </>
      }
    >
      <div className="stack">
        <div className="kind-cards" role="group" aria-label="Kind of source">
          {choices.source_kinds.map((each) => (
            <button key={each.id} type="button" className={`kind-card${each.id === job.source ? " active" : ""}`} aria-pressed={each.id === job.source} onClick={() => void chooseSource(each.id, each.needs_picture)}>
              <Icon name={KIND_ICON[each.id]} size={22} />
              <strong>{each.name}</strong>
              <span>{each.about}</span>
            </button>
          ))}
        </div>

        {job.dropped !== null && !kind?.needs_picture && (
          <Banner tone="info" title={`${fileName(job.dropped)} is ready to open`}>
            Say what it is first: a photo, clip art or a drawing.
          </Banner>
        )}
        {!kind && job.failure && (
          <Banner tone="danger" title="That file could not be opened">
            {sentence(job.failure.message)}
          </Banner>
        )}

        {kind?.needs_picture && (
          <Section title="The picture">
            {job.opening ? (
              <div className="row">
                <div className="grow">
                  <Progress progress={job.opening} />
                </div>
                <Button onClick={cancelOpening}>Cancel</Button>
              </div>
            ) : (
              <>
                {job.picture ? <PictureFacts picture={job.picture} /> : <p className="muted">A PNG, a JPEG or an iPhone's HEIC, whatever its name says, chosen here or dropped on the window. A camera file of 45 megapixels is fine: it is worked on at the size of the screen, and at full size only when the job is exported.</p>}
                <div className="row">
                  <Button primary={!job.picture} icon="folder" onClick={() => void choosePicture()}>
                    {job.picture ? "Choose another picture…" : "Choose a picture…"}
                  </Button>
                </div>
              </>
            )}
            {job.picture?.notes.map((note) => (
              <Banner tone="caution" key={note}>
                {note}
              </Banner>
            ))}
            {job.failure && (
              <Banner tone="danger" title="That file could not be opened">
                {sentence(job.failure.message)}
              </Banner>
            )}
          </Section>
        )}

        {kind && !kind.needs_picture && (
          <>
            <Banner tone="info">Text starts from no picture: you type it in the Adjust step. It always leaves as outlines, never as text, because {software} does not show text that is in an SVG.</Banner>
            {job.failure && <Banner tone="danger">{sentence(job.failure.message)}</Banner>}
          </>
        )}
      </div>
    </Screen>
  );
}
