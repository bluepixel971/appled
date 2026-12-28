import Link from "next/link";
import { Post, postMetadata } from "../../../components/post";

const SLUG = "windows-without-itunes";
export const metadata = postMetadata(SLUG);

export default function Page() {
  return (
    <Post slug={SLUG}>
      <p>
        The usual way to ask an iPhone about itself on Windows goes through Apple&apos;s own driver,
        which comes with iTunes. We wanted <code>appled scan</code> to work on a PC that has neither.
        It turns out that the phone says enough without them.
      </p>
      <h2>The model is in the version number</h2>
      <p>
        Every USB device introduces itself when you plug it in, with a maker, a product and a device
        version. Any program can read that, without a driver for the device. Apple uses the version
        to hold the model:
      </p>
      <pre className="shell">{"0x1703  →  17,3  →  iPhone17,3  →  iPhone 16"}</pre>
      <p>
        The first half is the generation and the second half the variant. Together with the product
        name, that gives the identifier Apple uses, and ipsw.me has the name that belongs to it.
      </p>
      <h2>Windows already knows the iOS version</h2>
      <p>
        The iOS version is not part of that introduction. But Windows treats an iPhone as a camera,
        so that you can copy photos from it, and its built-in driver for cameras and players asks
        the phone for its name and software version. appled reads the answer from Windows.
      </p>
      <p>
        This needs an unlocked phone. It can also be slow, so appled asks in the background and fills
        in the version when it arrives.
      </p>
      <h2>A serial number with a tail</h2>
      <p>
        At first, the version stayed empty on a real iPhone. appled matches the two sources by
        serial number, and the one from USB ended in 16 invisible zero characters. The two numbers
        looked the same on screen but were not equal. Removing the tail fixed it.
      </p>
      <h2>When you do need the driver</h2>
      <p>
        Backups, restores and most other tools still need Apple&apos;s driver.{" "}
        <code>appled install driver</code> gets it from Apple&apos;s installer and leaves iTunes out.
        See the <Link href="/docs#install-software">docs</Link>.
      </p>
    </Post>
  );
}
